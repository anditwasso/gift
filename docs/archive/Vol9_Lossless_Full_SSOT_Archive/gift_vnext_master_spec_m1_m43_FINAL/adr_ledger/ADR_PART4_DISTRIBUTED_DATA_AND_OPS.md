# Gift v1.0 Master Specification — Architecture Decision Record (ADR) Encyclopedia
## Part 4: Distributed Runtime, Persistence, Concurrency, Recovery Algebra, Multi-Tenant Capabilities & Day-2 Operations (`ADR-029` – `ADR-036`)

**Document Status:** Architecture-Frozen SSOT (Milestones 1–32 Reconciled)  
**Scope:** Distributed execution (`Zone B` / `dist_m2` and `Zone C` / `app_host`), persistence, schema evolution, structured concurrency, recovery algebra, multi-tenant capability security, bi-temporal/GDPR/streaming storage, AI agent airlocks, production flight recording, and Cloud-Native Day-2 SRE (`gift ops`).  
**Standing Principles Enforced:** Zero Arbitrary / Magic-Number Limits (Class 1 Laws vs. Class 2 `gift.toml [limits.*]`), Zero-`@` Pure Unified Intent Surface (7 Constructs, 30 Global Keywords), Wheel-First Anti-NIH, Honest Mitigations for Fundamental Laws #1–#5, and +0 LOC Wall 2 TCB Expansion.

---

## Executive Index of Part 4 ADRs

| ADR ID | Title | Core Locked Mechanism | Primary Rejected Alternatives | Origin Milestones |
| :--- | :--- | :--- | :--- | :--- |
| **ADR-029** | Durable Execution & Cross-Epoch Migration | Flat-trampoline `PersistedCps<S>` (`GSP2`) + Axiom A2 3-Tier Migration + Tarjan SCC `Box` + `DurableDeadline` | Async Rust `Future`/`Pin` serialization; Temporal external history replay | M18, M21, M22, M24, M27, M32 |
| **ADR-030** | Structured Concurrency & Cancellation | Zero-coloring `parallel`/`race`/`timeout` + Affine `Cont` with mandatory `Abort(Cont)` finalizer + Timed Affine MPST | Colored `async`/`await` + `tokio::spawn`; Goroutines; Purely linear or silently-dropped `Cont` | M18, M22, M23, M30, M32 |
| **ADR-031** | Unified Failure & Recovery Algebra | 4-Way Outcome Lattice (`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`) + 5-Level Idempotency Lattice + Laws R1–R8 & 6×6 Matrix | Flat `Result<T, E>` + ad-hoc retry middleware; Dynamic `is_retryable()` traits | M18, M22, M24, M32 |
| **ADR-032** | Zero-Ceremony Multi-Tenant Capabilities | `Session<out Role> + Tenant` algebraic effects + Rank-2 brand `'t` + `DurableLease` + `SystemCap.scope_tenant()` | Manual `ctx`/`actor`/`cap` parameter threading; Thread-local / `task_local!` globals | M27, M28, M32 |
| **ADR-033** | Idempotent Persistence & Outbox/Inbox | First-class `with Db.tx(idempotency: cmd.key)` + 3-Tier E2 Outbox + `EventInbox` + `FencingToken` + `EscrowQuota` | Manual idempotency tables; Dual-writes; Distributed 2PC/XA; Blind `PENDING` reset | M18, M22, M26, M27, M32 |
| **ADR-034** | Sharded Aggregates & Wire Evolution | 1M-Account `step_slice` (`ORDER BY ASC FOR UPDATE` + Frame Rule) + 3-Tier `#N` + Local `wire_name` BLAKE3 (`schema.lock`) + `spec unique` SQL Columns | Monolithic 64 KiB aggregate; Full-path wire hashes; Opaque `state_cbor`-only storage; `OFFSET` pagination | M24, M25, M26, M27, M30, M32 |
| **ADR-035** | Bi-Temporal, GDPR & 50GB Streaming | `std.bitemporal` + 3-Layer `GFENV1` Crypto-Shredding (`GFSHRED1` + LSN fence) + `GFCAS2` Merkle 50GB Resumable Checkpoints | In-place `UPDATE`/`DELETE`; Archive rewriting; In-memory `>16 MiB` buffering | M25, M26, M27 |
| **ADR-036** | AI Airlock, Flight Recorder & Day-2 SRE | `std.ai` Zone C->A->B `Untrusted<AgentProposal>` airlock + `GFTREC01` (`gift replay`) + `gift ops` 99.995% SLA + 4-Stage Strangler Fig | Direct LLM tool writes; Text-log debugging; Naive K8s shutdown/PITR; Blocking 3 AM hotfixes | M20, M24, M26, M27, M32 |

---

# ADR-029: Flat-Trampoline `PersistedCps<S>` + Axiom A2 Cross-Epoch Migration + Tarjan SCC `Box` vs. Async Rust Futures / Temporal External Replay

- **Status:** Locked (v1.0 Frozen)
- **Origin Milestones:** M18 (Second-Order Stress-Test), M21 Track 8 (~600 LOC Block-Based Lowering), M22 Track 5 (Weak Bisimulation & Axiom A2 Proofs), M24 Tracks 2 & 5 (`DurableDeadline` & Multi-Tenant Frame Quotas), M27 Track 1 (`GSP2` vs. `GFTSPAN2` Disambiguation), M32 Track 6 (`DurableLease`).
- **Scope / Layers:** Zone B (`dist_m2`), L3 CPS Lowering, L4 Storage/Lease Adapters.

## Context

High-stakes stateful backends (payment settlements, multi-day human approvals, escrow releases, 3-way bank reconciliations, and long-running Sagas) must suspend execution for seconds, days, or months, survive abrupt pod kills, rolling Kubernetes deployments, and VM suspends, and resume deterministically without duplicating external side effects.

Simultaneously, Gift v1.0 requires three hard invariants across its execution stack:
1. **Crash-Restart Weak Observational Bisimulation:** A durable workflow killed and resumed at *any* yield point must be observationally indistinguishable from an uninterrupted execution across AOT native binaries (`rustc`), `gift-vm` (`GFVM1`), and Tier 2 Deterministic Simulation Testing (`SimRuntime`).
2. **Compiler Simplicity & Determinism:** The CPS transform must be implementable without a 20,000-LOC custom coroutine compiler, must emit boring, auditable "Rust-0" (`#![forbid(unsafe_code)]`), and must produce bit-identical state hashes across machines (`gift build --verify-repro`).
3. **Zero-Downtime Rolling Evolution:** Production clusters run Epoch $N$ and Epoch $N+1$ workers simultaneously during rolling deploys; persisted in-flight workflows must never be bricked by routine code edits or silently violate strengthened Zone A `must` invariants upon resumption.

## Considered Options

1. **Option A — Async Rust `Future` / `Pin` State Machines with Serialized Futures:** Compile Gift workflows to `async fn`, rely on `rustc`'s generator transform, and serialize the resulting `Future` state.
2. **Option B — Temporal / Cadence External Event-Sourcing History Replay:** Persist an append-only log of external activity results and replay the workflow function from the beginning on every wake-up, intercepting completed commands from history.
3. **Option C — Selective Flat-Trampoline `PersistedCps<S>` (`GSP2`) + Axiom A2 3-Tier Cross-Epoch Migration + Tarjan SCC `Box` (Locked).**

## Rejected Alternatives & Exact Failure Modes

### Rejected: Option A — Async Rust `Future` / `Pin` Serialization
- **Failure Mode 1 (Unnameable & Self-Referential `!Unpin` Layouts):** Rust's `async fn` generates anonymous compiler-internal state machines containing raw self-referential pointers across `.await` points. They cannot be serialized safely without `unsafe` memory dumps, which are invalidated by ASLR, compiler upgrades, or trivial local variable reorderings.
- **Failure Mode 2 (Function Coloring Contamination):** Async Rust splits the entire language and standard library into colored `async` vs. sync worlds, infecting pure Zone A domain logic and breaking `#![no_std]` / `gift-vm` parity.
- **Failure Mode 3 (Unbounded Frame Bloat & Opaque Diagnostics):** Compiler-generated futures retain dead temporaries across `.await` points in many patterns, silently bloating persisted snapshots and preventing source-mapped time-travel debugging.

### Rejected: Option B — Temporal / Cadence External History Replay
- **Failure Mode 1 (Non-Determinism Hazard on Refactoring):** Because replay re-executes imperative workflow code from line 1, *any* refactor that reorders two pure calls, adds a log statement, changes a map iteration order, or upgrades a dependency triggers catastrophic runtime `NonDeterminismError` crashes on live production workflows.
- **Failure Mode 2 (Unbounded Replay Cost & `continue_as_new` Friction):** Long-running workflows accumulate tens of thousands of history events, causing $O(N)$ CPU/memory replay spikes on every wake-up and forcing developers to hand-code fragile `continue_as_new` state handoffs.
- **Failure Mode 3 (Dual-Source-of-Truth Drift):** Keeping an external workflow history store separate from the primary entity database (`Db.tx`) creates split-brain windows between workflow progress and domain state, breaking single-transaction atomicity.

### Rejected: Sub-Option — Naive Recursive CPS with Universal `Box` & Positional Discriminants
- **Failure Mode 1 (Discriminant Shift Corruption):** Using positional integer discriminants (`0, 1, 2`) for yield states causes inserting a single `if` branch above an existing yield to silently deserialize Epoch $N$ state into the wrong basic block in Epoch $N+1$.
- **Failure Mode 2 (Stack Overflow on `Drop` & CBOR DoS):** Unbounded recursive CPS frames exceed the CBOR decode depth ceiling (`64`) or overflow the OS thread stack when Rust's default recursive `Drop` unwinds deeply nested `Box<Frame>` chains.
- **Failure Mode 3 (`StepCtx` ABI Pollution & Secret Leakage):** Storing `pinned_flags` inside `StepCtx` broke the 32B `#[repr(C)] Copy` ABI (resolved in HC-01); allowing `Secret<T>` to cross a yield boundary persisted raw credentials to disk (`E-SEC-001`).

## Locked Decision

Gift v1.0 locks **Selective Flat-Trampoline `PersistedCps<S>`** lowered in a compact 4-module pipeline (`liveness`, `frame`, `schema_hash`, `emit` — ~600 LOC) directly from `CirBody` basic blocks:

1. **Flat Trampoline & Stable RPO Naming:**
   - Every durable function lowers to a flat `loop { match __bb { ... } }` trampoline over `CirBody` `BlockId`s.
   - Yield states are serialized with **named Reverse Post-Order (RPO) variants** (`#[serde(tag = "v_state", content = "data")]`), permanently banning positional integer discriminants.
2. **Minimal Live-Variable Frame Capture:**
   - At each resume block `b_res` receiving yield result `r`, the persisted frame captures strictly `frame_locals = live_in*[b_res] \ {r}`. Dead locals are dropped prior to serialization.
   - `Secret<T>` implements `!Persist` statically (`E-SEC-001`), preventing credentials from ever entering a CPS frame.
3. **Tarjan SCC Minimal `Box` & Iterative `Drop`:**
   - The call graph of CPS functions is partitioned via Tarjan's Strongly Connected Components (SCC) algorithm.
   - Non-recursive calls inline child frames flatly into the parent enum (zero heap indirection). **Only** call edges inside non-trivial recursive SCCs use `Box` to break infinite Rust type size, paired with an **iterative `Drop`** implementation to eliminate unwind stack overflow.
   - Enforces the Class 1 physical law `limits.codec.max_decode_depth (64) > 3 * limits.durable.max_cps_recursion_depth (16)`.
4. **Canonical `GSP2` Envelope & `CpsFrameHeader`:**
   - `GSP2` is strictly reserved for `PersistedCps<S>` snapshots (disambiguated from `GFTSPAN2` debug/span tables per NC-04).
   - Envelope layout: `PersistedCps<S> { epoch: u64, schema_hash: [u8; 32], fence_token: u64, payload: S }`, where `schema_hash` is a **span-free BLAKE3** hash (`GIFT:CPS:SCHEMA:V1\0`) so comments, formatting, and line-number shifts never invalidate persisted snapshots.
   - Zone B metadata (`TraceCtx`, `pinned_flags` from `std.flags::eval_pinned`, and `DurableDeadline`) lives in `CpsFrameHeader`, keeping Zone A's `StepCtx` strictly 32B `#[repr(C)] Copy` (HC-01).
   - `DurableDeadline` stores dual-clock state `(remaining_ns, checkpoint_wall, host_boot_id)` backed by `CLOCK_BOOTTIME` / `mach_continuous_time` so VM pauses and NTP backward jumps never cause premature or infinite sleeps.
5. **Axiom A2 — 3-Tier Compile-Time Cross-Epoch Migration Classifier (L1/L3):**
   - **Tier I (Additive Data):** Trailing defaultable fields or newly added unreachable variants with unchanged CFG and unchanged `must` invariants -> compiler synthesizes automatic `From<State_N> for State_N1` upcast.
   - **Tier II (Breaking Data / Same Control Cut):** Renamed or reshaped fields with identical yield-point topology -> requires a pure, total migration lens (`N -> N+1`) statically verified to emit zero `E2` effects and preserve all Zone A `must` invariants.
   - **Tier III (Control / Invariant / Compensation Cut):** New/reordered `E2` steps, altered `compensate` frames, or strengthened Zone A `must` invariants -> activates bounded version-pinned drain (`drain_ttl`, default 24h).
   - **Long-Lived Drain Deadlock Prevention:** Any workflow whose `sleep`/`await` can exceed `drain_ttl` (or is long-lived) **must** declare an explicit cutover policy returning `MigrateOutcome<State_N1>`: `Upcast` (permitted iff `verify()` proves new Zone A `must` invariants hold), `CompensateAndRestart`, or `Quarantine`. Deploys that would strand long-lived workflows without a cutover policy fail at compile time.
   - **Rolling-Deploy Skew & Immutable Compensation:** Workers advertise `supported_epochs` in L4 lease claims; Epoch $N$ workers never claim `epoch > N`. Completed steps push self-contained `CompensateFrame { epoch, action_id, args_bytes }` executed via a retained L4 `CompensateRegistry`.
6. **Multi-Tenant Frame & Checkpoint Quotas (`gift.toml [limits.durable]`):**
   - Class 2 configurable defaults: `max_cps_frame_bytes = 262_144` (warn `65_536`), `max_cps_checkpoints = 10_000` (enforcing `continue_as_new` hygiene), `max_compensate_frames = 256`, and tenant-scoped write-ahead `CasRef` offloading for payloads `> 4 KiB`.

## Formal / Practical Consequences

- **Formal Guarantees:** M22 Track 5 proves weak observational bisimulation between direct-style algebraic effects and the flat-trampoline `PersistedCps<S>` under arbitrary crash-restart injection, soundness and CFG-minimality of `frame_locals`, and bounded drain termination with Saga compensation preservation under Axiom A2.
- **Operational & Performance Consequences:** Zero replay overhead ($O(1)$ direct jump into `__bb` on resume); zero heap allocation for non-recursive yield chains; deterministic `GSP2` snapshots enable exact differential fuzzing (`CirBody` interpreter vs. `core_m0` vs. crash-at-every-yield `PersistedCps`).
- **Trade-offs & Residual Boundaries:** Tier III structural refactors on multi-month workflows require explicit cutover policies (`Upcast` / `CompensateAndRestart` / `Quarantine`). This friction is intentional: it converts silent production data corruption into an explicit compile-time engineering decision.

## Cross-References

- **Related ADRs:** ADR-030 (Structured Concurrency & `Abort(Cont)`), ADR-031 (Recovery Algebra & Saga Compensation), ADR-032 (`DurableLease` Re-Validation), ADR-033 (`FencingToken` & E2 Outbox), ADR-035 (`GFCAS2` Streaming Checkpoints).
- **Spec Documents:** `04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `06_DISTRIBUTED_RUNTIME_AND_BACKEND_PRIMITIVES.md`, `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md` (NC-04, HC-01, HC-10), `APPENDIX_B_GIFT_TOML_LIMITS.toml`.

---

# ADR-030: Zero-Coloring Structured Concurrency (`parallel` / `race` / `timeout`) + Affine `Cont` Mandatory Cancel Finalizer (`Abort(Cont)`)

- **Status:** Locked (v1.0 Frozen)
- **Origin Milestones:** M18 (Timed Affine MPST), M22 Track 6 (MPST Session Fidelity & Timed Deadlock-Freedom), M23 Track 4 (Structured Concurrency & Linear Cancellation), M30 Track 7 (Zero-Coloring `parallel`/`race`), M32 Track 10 (Wadler Critique — Affine `Cont` Mandatory Cancel Finalizer).
- **Scope / Layers:** L0 Core Calculus ($\lambda_{\text{Gift}}$), L1 MVS-2A Ownership, L2 Effects (`std.conc`, `std.session`), Zone B (`dist_m2`).

## Context

Backend services routinely fan out concurrent I/O calls, race primary vs. hedged requests, and impose strict latency budgets. Traditional concurrency models introduce three systemic defects:
1. **The Function Coloring Problem:** `async`/`await` splits functions, traits, and closures into incompatible sync and async halves.
2. **Orphan Tasks & Data Races:** Unstructured spawning (`tokio::spawn`, `go f()`) allows child tasks to outlive their lexical scope, access torn state, or leak open connections and database locks.
3. **The Linear-Continuation vs. Error-Abort Paradox (Wadler M32 Critique):** In an algebraic effect system with 1-shot linear continuations (`Cont`) and fallible returns (`-> T ! E`), if an effect handler executes `fail e` *without* calling `resume(k, v)`, a strictly linear `Cont` cannot be dropped (blocking error handling), whereas a naive affine `Cont` that silently discards `k` skips inner `ScopeLease` drops and `CompensateFrame` unwinds—leaking resources and breaking Sagas.

## Considered Options

1. **Option A — Colored `async`/`await` + Detached `tokio::spawn` / `Future` Combinators.**
2. **Option B — Unstructured Green Threads (Goroutines) with Cooperative `context.Context` Channels.**
3. **Option C — Zero-Coloring Lexical Structured Concurrency (`parallel`/`race`/`timeout`) over Algebraic Effects + Affine `Cont` with Mandatory Cancel Finalizer (`Abort(Cont)`) + Timed Affine MPST (Locked).**

## Rejected Alternatives & Exact Failure Modes

### Rejected: Option A — Colored `async`/`await` + `tokio::spawn`
- **Failure Mode 1 (Ecosystem Bifurcation):** Every higher-order combinator (`map`, `filter`, `fold`, retry wrappers) must be duplicated into sync and async variants, inflating cognitive load and LLM `pass@1` failure rates.
- **Failure Mode 2 (Silent Cancellation Drop):** Dropping a Rust `Future` in `tokio::select!` aborts it at an arbitrary `.await` point without giving the loser a structured async cleanup phase, leaving half-written sockets or uncompensated Saga steps.

### Rejected: Option B — Unstructured Goroutines + `context.Context`
- **Failure Mode 1 (Goroutine Leaks & Shared-Memory Races):** Detached tasks escape their lexical scope; forgotten `ctx.Done()` checks leak memory and connections indefinitely; shared pointers allow silent data races.
- **Failure Mode 2 (Non-Deterministic Scheduling):** Preemptive runtime scheduling makes exact bug reproduction impossible in deterministic simulation.

### Rejected: Purely Linear `Cont` or Naive Affine `Cont`
- **Failure Mode 1 (Purely Linear `Cont`):** Forbids `fail e` inside a handler before calling `resume`, making early error propagation inside effect handlers impossible without contorted dummy resumes.
- **Failure Mode 2 (Naive Affine `Cont`):** Silently dropping `Cont` on `fail e` or `race` cancellation bypasses inner `ScopeLease` cleanup and `CompensateFrame` unwinding, silently leaking locks, streams, and external reservations.

## Locked Decision

1. **Zero-Coloring Lexical Structured Concurrency (D15):**
   - `parallel` and `race` are frozen global keywords (part of the exact 30-word budget); `timeout` is contextual.
   - No `async` or `await` keywords exist anywhere in Gift v1.0. Direct-style algebraic effect functions compile identically to `PersistedCps<S>` (Zone B), Tokio (Zone C), Embassy (`#![no_std]` embedded), and Tier 2 DST (`SimRuntime`).
   - **Lexical Polling & DST Equivalence:** `parallel`/`race` poll branches in deterministic lexical order, which maps 1-to-1 to `SimRuntime`'s `EventPQ` priority enumeration `(virtual_time, priority, node_id, seq_no)`.
2. **Strict MVS-2A Branch Isolation & `!CPS` Barriers:**
   - Concurrent branches must satisfy disjoint mutable ownership $\Gamma_1 \bowtie \Gamma_2$; overlapping `var` access across branches fails statically (`E-MVS-PARALLEL-VAR-RACE`, `E-MEM-LINEAR-SPLIT`).
   - Escaping closures capturing `var` are statically banned (`E-MVS-VAR-ESCAPE`).
   - Non-CPS lexical leases (`Db.tx`, `SyncPinLease`) are statically prohibited from crossing `parallel`/`race` boundaries (`E-EFF-CPS-IN-NONCPS`).
3. **Mandatory Loser Drain in `race`:**
   - When one branch of `race` completes, all losing branches receive a structured `Cancel` signal and **must finish draining** (executing their `Abort(Cont)` finalizers and LIFO compensations) before the `race` expression returns. Zero orphan tasks can ever exist.
4. **Wadler M32 Lock — Unified `Fail<E>` Row-Effect & Affine `Cont` with Mandatory `Abort(Cont)` Finalizer:**
   - In core $\lambda_{\text{Gift}}$, `! E` is not a disconnected second effect channel; it desugars to a distinguished 0-shot (`!Resume`) row-effect `Fail<E>` inside the unified Remy effect row:
     `A -> B ! E with R  ≡  A -> B with [Fail<E> | R]`
     with `catch` serving as the canonical `handle Fail<E>` form.
   - `Cont` is formalized as **affine-with-mandatory-cancel-finalizer**: a continuation is either resumed once (`Resume(Cont, v)`) or explicitly aborted (`Abort(Cont)`). Dropping `Cont` on `fail e` or `race` loss invokes `Abort(Cont)`, which deterministically unwinds every inner `ScopeLease` (`R-Affine-Drop`) and `CompensateFrame` in strict LIFO order before `fail e` propagates.
   - Higher-order functions (`map`, `filter`, `fold`) default to implicit row-and-error polymorphism (`E = Never, ..e = {}`) lowered via `@inline_anf`, eliminating double-polymorphism tax on callbacks.
5. **Timed Affine MPST (`std.session`, v2.0 Distributed Seam):**
   - `Chan<S>` is Rust-affine on unwind and L1-linearly checked on normal paths (must reach `End` or `abort(reason)`).
   - Every distributed `Recv` / `Branch` requires a mandatory bounded deadline `D`, lowering to `Result<(Msg, Chan<Cont>), SessionAbort>`.
   - `Chan::drop` on `S != End` performs **zero async I/O**: it synchronously enqueues a non-blocking `CancelSignal` (e.g., QUIC `RESET_STREAM`) so all $k$ protocol roles unwind without deadlock.
   - `E2` effects inside a session must register their `compensate` frame *before* the `send`/`recv` boundary; `SessionAbort` triggers reverse-order Saga compensation in the enclosing `Durable` scope, never inside `Drop`.

## Formal / Practical Consequences

- **Formal Guarantees:** Zero orphan tasks (structured lifetime invariant), zero data races across concurrent branches (MVS-2A $\Gamma_1 \bowtie \Gamma_2$), zero leaked leases/compensations on handler `fail` (`Abort(Cont)`), and timed deadlock-freedom with session fidelity for distributed MPST (M22 Track 6).
- **Operational & Performance Consequences:** Eliminates the `sync`/`async` duplication across all 30 frozen `std.*` modules; deterministic lexical polling guarantees that concurrent race bugs discovered in production replay bit-for-bit in `gift replay`.
- **Trade-offs & Residual Boundaries:** Mandatory loser drain in `race` means `race` latency is bounded by `max(winner, loser_cancel_drain)`; because `Chan::drop` and `CancelSignal` are non-blocking and compensation budgets are bounded (`[limits.saga]`), drain remains strictly bounded. Full multi-party MPST (`std.session`) is architected cleanly on this seam and scheduled for v2.0 per the M24 CTO cutline.

## Cross-References

- **Related ADRs:** ADR-029 (`PersistedCps<S>`), ADR-031 (Outcome Lattice & 6×6 Nesting Matrix), ADR-033 (`!CPS` `Db.tx` Barrier), ADR-036 (`SIGTERM` Phase 2 MPST Drain).
- **Spec Documents:** `02_PARETO_DECISION_LEDGER_15.md` (D05, D08, D15), `03_FORMAL_THEORY_3ZONE_MVS2A.md`, `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 10 #1 Wadler, #5 Matsakis).

---

# ADR-031: 4-Way Outcome Lattice (`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`) + 5-Level Idempotency Lattice + 8 Recovery Algebra Laws (R1–R8) & 6×6 Nesting Matrix

- **Status:** Locked (v1.0 Frozen)
- **Origin Milestones:** M18 (3-Way E2 Classification), M22 Track 6 (E2 Linearizability & Saga Compensation), M24 Track 5 (Outage Parking & Circuit Breakers), M32 Track 7 (Unified Failure, Recovery, Retry, Timeout & Saga Algebra).
- **Scope / Layers:** L0/L2 Effect & Type System, Zone B (`dist_m2`), L3 Static Recovery Checker.

## Context

Production distributed systems do not merely succeed or fail—they exhibit four fundamentally different terminal outcomes: normal value completion (`Ok`), typed domain/transient failure (`Fail`), structured cancellation/deadline expiration (`Cancel`), and ambiguous unrecoverable failure (`Halt`, such as a crash mid-flight during a non-idempotent wire transfer).

When languages collapse these four outcomes into a flat `Result<T, E>` or unchecked exceptions and layer ad-hoc retry, timeout, transaction, and Saga libraries on top, subtle nesting interactions cause severe production outages:
- Wrapping a non-idempotent external API call in a retry loop silently double-charges customers.
- Nesting a retry loop or sleep *inside* a database transaction holds row locks across exponential backoff, exhausting PgBouncer pools.
- A generic `catch` block accidentally swallows `Cancel` (breaking `SIGTERM` shutdown) or `Halt` (masking an ambiguous wire transfer).
- A forward `timeout` expires and immediately kills the `compensate` rollback handler with `0ms` remaining.

## Considered Options

1. **Option A — Flat `Result<T, E>` / Exception Hierarchy + Untyped Retry/Saga Libraries.**
2. **Option B — Dynamic `Error::is_retryable() -> bool` Trait + Runtime Saga Middleware.**
3. **Option C — Formal 4-Way Outcome Lattice + 5-Level Idempotency Lattice + 8 Algebraic Laws (R1–R8) + Statically Checked 6×6 Nesting Matrix (Locked).**

## Rejected Alternatives & Exact Failure Modes

### Rejected: Option A — Flat `Result<T, E>` + Ad-Hoc Retry Middleware
- **Failure Mode 1 (Double-Execution of Non-Idempotent Side Effects):** Retry decorators cannot statically distinguish a pure read from an `OpaqueNonIdempotentE2` wire transfer, leading to silent double-charges under network timeouts.
- **Failure Mode 2 (Lock-Hold Amplification):** Placing `Retry` inside `Db.tx` holds Postgres locks during backoff waits, causing cascading connection-pool starvation across tenants.
- **Failure Mode 3 (Swallowed Cancellation / Ambiguity):** Broad `catch` clauses intercept cancellation or ambiguous halt signals, turning clean shutdowns into hangs and unknown external states into silent data corruption.

### Rejected: Option B — Dynamic `is_retryable()` Trait
- **Failure Mode 1 (Runtime-Only Discovery):** Misclassified operations or illegal `compensate` bodies are only discovered during a 3 AM outage rather than at `gift check` time.
- **Failure Mode 2 (Non-Compositional):** A function calling one `Idempotent` effect and one `OpaqueNonIdem` effect has no static mechanism to compute the composite idempotency class of the whole block.

## Locked Decision

Gift v1.0 formalizes failure and recovery as a **statically checked algebraic lattice system** (M32 Track 7) adding zero new global keywords and +0 LOC to Wall 2:

### 1. The 4-Way Outcome Lattice
$$
\text{Ok}(v) \sqsubseteq \text{Fail}(e) \sqsubseteq \text{Cancel}(\text{tid}, r) \sqsubseteq \text{Halt}(h)
$$
- **`Ok(v)`**: Normal typed value completion.
- **`Fail(e)`**: Typed recoverable domain or transient error (`! E` / `Fail<E>`). Interceptable by `catch` and `Retry`.
- **`Cancel(tid, r)`**: Structured cancellation (parent `race` loss, `timeout` expiration, or `SIGTERM` drain) tagged with token ID `tid` and reason `r`. Bypasses `catch`; triggers LIFO `compensate` unwind.
- **`Halt(h)`**: Ambiguous or invariant-fatal halt (e.g., `AMBIGUOUS_HALT` on an `OpaqueNonIdempotentE2` crash). Strictly dominates all other outcomes in joins; bypasses `catch`; **freezes** remaining `compensate` frames for fenced operator resolution (`gift ops resolve-halt`).

### 2. The 5-Level Idempotency Lattice
$$
\text{Pure} \sqsubseteq \text{ReadOnly} \sqsubseteq \text{Idempotent} \sqsubseteq \text{Reconcilable} \sqsubseteq \text{OpaqueNonIdem}
$$
Every effect operation carries a static idempotency rank. Sequential or concurrent composition computes the lattice join ($\sqcup$), so a block containing even one `OpaqueNonIdem` call inherits `OpaqueNonIdem`.

### 3. The 8 Recovery Algebra Laws (R1–R8)
- **Law R1 (Join Dominance):** In `parallel` and `race`, the combined outcome respects lattice dominance: `Halt` dominates `Cancel`, `Cancel` dominates `Fail`, and `Fail` dominates `Ok`. Specifically, a `Halt` in any branch of `race` cannot be discarded even if another branch returned `Ok`.
- **Law R2 (Strict `catch` Scoping):** `catch` intercepts **`Fail(e)` ONLY**. `Cancel` and `Halt` propagate straight through `catch` without being caught, guaranteeing structured cancellation and fail-closed ambiguity handling.
- **Law R3 (Retry Idempotency Gate):** `Retry` is statically permitted iff the body's composite idempotency rank is `<= Reconcilable`:
  - `Pure` / `ReadOnly` / `Idempotent` -> safe for automatic backoff retry.
  - `Reconcilable` -> runtime must invoke `reconcile(client_ref)` before retrying.
  - `OpaqueNonIdem` -> hard compile error **`E-REC-RETRY-NON-IDEMPOTENT`**.
- **Law R4 (Compensate Idempotency Gate):** Because a worker may crash *during* Saga rollback and re-execute the compensation frame, every `compensate` body must have idempotency rank `<= Reconcilable`. Wrapping `OpaqueNonIdem` in `compensate` fails statically with **`E-REC-COMPENSATE-NON-IDEMPOTENT`**.
- **Law R5 (Transaction / Retry Ordering & `!CPS` Barrier):** `Db.tx` exposes outer idempotency `Idempotent` (under serialization/conflict retry), making `Retry { with Db.tx { ... } }` canonical. Conversely, nesting `Retry`, `timeout`, or any CPS-suspending effect *inside* `Db.tx` is statically rejected via **`E-EFF-CPS-IN-NONCPS`**.
- **Law R6 (Compensation Deadline Unmasking):** Entering a `compensate` frame automatically **unmasks** any expired forward `timeout` token and executes under an independent rollback budget configured in `gift.toml [limits.saga]`, ensuring forward timeouts never abort cleanup.
- **Law R7 (LIFO Unwind vs. `Halt` Freeze):** `Fail` and `Cancel` unwind registered `CompensateFrame`s in strict LIFO order. `Halt` immediately **freezes** the remaining compensation stack and parks the workflow in `Quarantine` / `AMBIGUOUS_HALT` so automated rollback never reverses a payment whose external status is unknown.
- **Law R8 (Deterministic Recovery in DST):** All retry backoffs, jitter, and timeout expirations source their entropy and clocks from `StepCtx` / `SimRuntime` `EventPQ`, ensuring bit-exact replay of recovery cascades.

### 4. The Complete 6×6 Nesting Matrix (Outer Row × Inner Column)

| Outer \ Inner | `Db.tx` | `Retry` | `timeout` | `compensate` | `parallel` / `race` | `catch` |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`Db.tx`** | Nested Savepoint (bounded) | **REJECT** (`E-EFF-CPS-IN-NONCPS`) | **REJECT** (`E-EFF-CPS-IN-NONCPS`) | **REJECT** (TX uses ACID rollback, not Saga) | **REJECT** (`E-EFF-CPS-IN-NONCPS`) | **Valid** (`Fail` caught; uncaught rolls back TX) |
| **`Retry`** | **Canonical** (retries TX conflicts) | **Valid** (inner exhausts before outer) | **Canonical** (per-attempt deadline) | **Valid** (inner Saga rolls back per attempt) | **Valid** (if branches `<= Reconcilable`) | **Valid** (handled `Fail` does not trigger retry) |
| **`timeout`** | **Canonical** (caps TX + statement timeout) | **Canonical** (total deadline across attempts) | **Valid** (`min(outer, inner)` deadline) | **Valid** (R6 unmasks expired forward timeout) | **Canonical** (cancels & drains all branches) | **Valid** (`Cancel` bypasses inner `catch`, R2) |
| **`compensate`** | **Canonical** (atomic state + outbox enqueue) | **Valid** (if `<= Reconcilable`, R3/R4) | **Valid** (bounded step; R6 protects rollback) | **Canonical** (strict LIFO stack, R7) | **Valid** (completed branches register LIFO frames) | **Valid** (`catch` suppresses unwind; uncaught triggers LIFO) |
| **`parallel` / `race`** | **Valid** (independent TX per branch, disjoint state) | **Valid** (per-branch retry) | **Valid** (per-branch deadline) | **Valid** (branch-local LIFO; `race` loser unwinds) | **Valid** (structured tree; R1 join dominance) | **Valid** (branch-local `Fail` handling) |
| **`catch`** | **Canonical** (handles rolled-back TX `Fail`) | **Canonical** (handles post-retry `Fail`) | **Valid** (handles inner `Fail`; `Cancel` bypasses, R2) | **Valid** (handles `Fail` *after* LIFO unwind completes) | **Valid** (handles joined `Fail`; `Cancel`/`Halt` bypass) | **Valid** (inner-to-outer `Fail` narrowing) |

## Formal / Practical Consequences

- **Formal Guarantees:** Eliminates an entire class of production corruption bugs (non-idempotent retries, lock-held backoffs, swallowed cancellations, aborted compensations) at compile time with zero runtime overhead.
- **Operational & Performance Consequences:** Database connections are never held across network retries or sleeps; Saga rollbacks execute reliably even under forward timeout storms; `Halt` dominance prevents automated chaos amplification during ambiguous bank/gateway outages.
- **Trade-offs & Residual Boundaries:** Developers must annotate external Zone C adapters honestly with their true idempotency tier (`IdempotentE2`, `ReconcilableE2`, or `OpaqueNonIdempotentE2`); mislabeling a non-idempotent third-party endpoint as `IdempotentE2` is an external oracle boundary (mitigated via `pact_consumer` contract chaos and `std.reconcile` per Law #3).

## Cross-References

- **Related ADRs:** ADR-029 (`CompensateFrame` persistence), ADR-030 (`Abort(Cont)` & `race` loser drain), ADR-033 (3-Tier E2 Outbox & `with Db.tx(idempotency: ...)`), ADR-036 (`gift ops resolve-halt`).
- **Spec Documents:** `06_DISTRIBUTED_RUNTIME_AND_BACKEND_PRIMITIVES.md`, `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 7), `APPENDIX_B_GIFT_TOML_LIMITS.toml`.

---

# ADR-032: Zero-Ceremony `Session<out Role> + Tenant` Algebraic Effects with Rank-2 Existential Brand `'t` vs. `ctx` Threading vs. Thread-Local Globals

- **Status:** Locked (v1.0 Frozen)
- **Origin Milestones:** M27 Track 3 (`std.auth` Sealed `Principal`/`TenantCap`/`AuthzProof` & Postgres `FORCE RLS`), M28 Track 9 (NC-01 & HC-06 `SystemCap.scope_tenant()`), M32 Track 6 (Zero-Ceremony `Session<out Role> + Tenant` + Rank-2 Brand `'t` + `DurableLease`).
- **Scope / Layers:** L0/L2 Algebraic Effects (`std.auth`), Zone B (`dist_m2`), Zone C (`app_host` HTTP/gRPC & Postgres RLS).

## Context

Multi-tenant B2B and financial backends face a brutal ergonomics-vs-security dilemma:
- Every query, cache lookup, outbox row, and domain transition must be strictly isolated to the authenticated tenant and authorized role.
- Yet threading `(ctx, principal, tenant_cap, authz_proof, shard)` explicitly through 10–15 layers of business logic creates unbearable signature bloat, tempts engineers into opaque god-object `AppContext` structs, and degrades LLM `pass@1` accuracy.
- Conversely, hiding identity in ambient thread-locals (`tokio::task_local!`, Java `ThreadLocal`, Go `context.Context`) destroys compile-time guarantees, permits silent tenant shadowing, breaks across background workers or `PersistedCps<S>` resumptions, and invites catastrophic cross-tenant data leaks.

## Considered Options

1. **Option A — Explicit Parameter Threading (`ctx`, `actor`, `tenant_cap`, `shard` on every function).**
2. **Option B — Ambient Thread-Local / `tokio::task_local!` / Dynamic `context.Context` Bags.**
3. **Option C — Zero-Ceremony `effect Session<out Role: RoleSpec>` + `effect Tenant` with Rank-2 Existential Brand `'t`, Composite `Handler<Session<Role> + Tenant>`, `SystemCap<JobTag>.scope_tenant()`, and `DurableLease<Role, Tenant>` (Locked).**

## Rejected Alternatives & Exact Failure Modes

### Rejected: Option A — Explicit `ctx` / `cap` Parameter Threading
- **Failure Mode 1 (Ceremony & Signature Churn):** Adding a new capability or role check forces touching dozens of intermediate signatures, breaking Salsa early-cutoff and inflating PR diffs.
- **Failure Mode 2 (God-Object Collapse):** To escape parameter bloat, teams inevitably collapse capabilities into a single untyped `AppCtx` carrying admin privileges everywhere, violating least privilege.

### Rejected: Option B — Thread-Local / `task_local!` / Dynamic `context.Context`
- **Failure Mode 1 (Runtime Missing-Key Panics):** Forgetting to attach a tenant or auth middleware compiles cleanly and crashes (or worse, defaults to empty tenant `""`) in production.
- **Failure Mode 2 (Silent Tenant Shadowing & Cross-Tenant Bleed):** Calling a helper that rebinds a thread-local tenant silently leaks Tenant A's loaded entities into Tenant B's writes.
- **Failure Mode 3 (Stale Authority on Durable Resume):** Background jobs and resumed workflows either lose thread-local context entirely or blindly trust a JWT that was revoked 3 days earlier.

## Locked Decision

Gift v1.0 locks **Zero-Ceremony Capability & Multi-Tenant Flow** via Remy row-polymorphic algebraic effects and Rank-2 existential branding (M27 Track 3 + M32 Track 6):

1. **Canonical Sealed Identity Primitives (`std.auth`, NC-01):**
   - `Principal<C>`, `TenantCap<T>`, and `AuthzProof<P, R>` are the sole canonical auth types (legacy `ActorScope` / `ActorTenant` permanently purged).
   - Unauthenticated endpoints that fail to declare an explicit public boundary fail statically with **`E-AUTH-UNCHECKED-ENDPOINT`**.
2. **Single-Point Boundary Installation:**
   - At HTTP/gRPC ingress, a single lexical block `with Auth.authenticate(req)? { ... }` installs the composite `Handler<Session<Role> + Tenant>`.
   - Intermediate business functions simply declare `with Session<Member>, Tenant` (or inherit them transparently via row polymorphism) with zero parameter threading and zero ambient global state.
3. **Rank-2 Existential Tenant Brand `'t` (`ST`-Style Static Isolation):**
   - Entering a `Tenant` handler mints a fresh existential brand `'t` that cannot escape its lexical scope.
   - **Non-Shadowing Law (`Tenant ∉ Δ`):** Attempting to install a second `Tenant` handler inside an active `Tenant` scope is a hard compile error (**`E-EFF-SHADOWED-TENANT`**).
   - **Brand Non-Escape & Anti-Mix Law:** Entity handles, `Db` queries, and `std.cache` entries (`&TenantCap<T>`, HC-01) are parameterized by `'t`. Passing a Tenant A value into a Tenant B scope or escaping `'t` fails statically with **`E-EFF-TENANT-BRAND-MISMATCH`** / **`E-AUTH-CROSS-TENANT-MIX`**.
4. **Covariant Role Attenuation (`out Role: RoleSpec`):**
   - `Session<out Role>` is covariant in `Role`: a caller holding `Session<Admin>` can seamlessly invoke a helper requiring `Session<Member>`. Attempting to call an `Admin` function from a `Member` scope fails statically (**`E-EFF-ROLE-ESCALATION`**).
5. **Audited Impersonation & Background Claimer Escalation (HC-06):**
   - `Session<SystemAdmin>` may explicitly cross tenant boundaries ONLY via `with Tenant.impersonate(target, reason: "...")`, which emits a tamper-evident entry into `GFAUDIT1` and introduces a fresh brand `'t2` disjoint from any outer scope.
   - Background workers (E2 outbox claimers, `std.cron` schedulers, `std.events` inbox consumers) hold a non-forgeable `SystemCap<JobTag>` and enter per-row tenant isolation via **`SystemCap<JobTag>.scope_tenant(row.tenant_id)`** (HC-06), automatically setting Postgres session variables for **`FORCE ROW LEVEL SECURITY`**.
6. **Defense-in-Depth AuthZ & `DurableLease<Role, Tenant>`:**
   - Zone A supports SMT-verifiable RBAC/ABAC policy theorems; Zone C integrates wheel-first Zanzibar ReBAC (`spicedb-grpc-tonic` / `openfga-client` over `tonic` with `ZedToken` consistency defeating the New Enemy problem) plus `jsonwebtoken`/`openidconnect`/`webauthn-rs` over `rustls`+`aws-lc-rs`, all mirrored in `SimAuthzGraph` for Tier 2 DST.
   - Across `PersistedCps<S>` yields, ambient `Session` is NOT serialized as a permanently valid token; instead, workflows capture a **`DurableLease<Role, Tenant>`** that deterministically re-validates revocation and permissions upon resume.

## Formal / Practical Consequences

- **Formal Guarantees:** Compile-time elimination of cross-tenant data mixing (`E-AUTH-CROSS-TENANT-MIX`, `E-EFF-TENANT-BRAND-MISMATCH`), unauthorized privilege escalation (`E-EFF-ROLE-ESCALATION`), and forgotten endpoint authentication (`E-AUTH-UNCHECKED-ENDPOINT`), backed at runtime by Postgres `FORCE ROW LEVEL SECURITY`.
- **Operational & Performance Consequences:** Zero runtime allocation for rank-2 brand `'t` (erased completely at compile time); 100% mockable in Tier 2 DST without environment globals; ~40–60% reduction in function signature noise compared to explicit `ctx` threading.
- **Trade-offs & Residual Boundaries:** Legitimate cross-tenant operations (e.g., platform billing rollups or support impersonation) cannot bypass the brand system silently—they must explicitly use `SystemCap<JobTag>.scope_tenant()` or audited `Tenant.impersonate(...)`.

## Cross-References

- **Related ADRs:** ADR-029 (`PersistedCps<S>` resume), ADR-033 (`gift_idempotency` tenant scoping & `FORCE RLS`), ADR-034 (Sharded `design` RLS), ADR-036 (`std.ai` RBAC airlock).
- **Spec Documents:** `06_DISTRIBUTED_RUNTIME_AND_BACKEND_PRIMITIVES.md`, `11_M27_M30_FORENSIC_ERRATA_AND_ZERO_MAGIC_LIMITS.md` (NC-01, HC-01, HC-06), `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 6).

---

# ADR-033: First-Class `with Db.tx(idempotency: cmd.key)` + 3-Tier E2 Outbox/Inbox + `EscrowQuota`/`FencingToken` vs. Manual Idempotency Tables

- **Status:** Locked (v1.0 Frozen)
- **Origin Milestones:** M18 (3-Tier E2 Outbox & `DISPATCHING` Fence), M22 Track 6 (Outbox Linearizability), M24 Track 5 (DRR Fairness & 2-Tier Circuit Breakers), M26 Track 10 (Law #5 `EscrowQuota` & `LocalHome<R>`), M27 Track 4 (Symmetric `std.events` Outbox+Inbox), M32 Track 10 (Stripe Principal Lock — First-Class `Db.tx(idempotency: ...)`).
- **Scope / Layers:** Zone B (`dist_m2`), Zone C (`app_host` `sqlx` / `rdkafka` / `async-nats` / `aws-sdk-sqs`), L4 Storage & Messaging.

## Context

Under Fundamental Law #5 (CAP, FLP, and the Two Generals Problem), clients retry timed-out HTTP requests, message brokers deliver duplicates, workers stall mid-GC or split-brain after network partitions, and databases cannot participate in atomic 2PC with external payment gateways (Stripe, SWIFT, SMTP).

In conventional backends, teams hand-roll idempotency tables and background outbox pollers per service. The Stripe Principal Engineer's M32 Track 10 audit highlighted that even with a sound outbox, omitting **first-class transactional idempotency** on ingress `Db.tx` blocks leaves payment endpoints vulnerable to double-charges on client retry and silent semantic bugs when a client reuses an idempotency key with a different payload.

## Considered Options

1. **Option A — Manual Idempotency Tables + Direct External HTTP Calls (Dual-Write).**
2. **Option B — Distributed 2PC / XA Transactions across DB and External Services.**
3. **Option C — First-Class `with Db.tx(idempotency: cmd.key)` + Single-TX 3-Tier E2 Outbox with `DISPATCHING(epoch, fence_token)` + Symmetric `EventInbox` + `EscrowQuota`/`LocalHome<R>` (Locked).**

## Rejected Alternatives & Exact Failure Modes

### Rejected: Option A — Manual Idempotency Tables & Dual-Writes
- **Failure Mode 1 (Dual-Write Split-Brain):** Calling an external payment API *after* `Db.tx` commits loses the charge if the pod crashes in between; calling it *before* commit leaks the charge if the DB rolls back.
- **Failure Mode 2 (Silent Payload-Mismatch Replay):** Hand-rolled idempotency tables routinely check only `WHERE key = $1` without verifying a cryptographic hash of the request payload, silently returning a cached `$10` success for a retried `$100` request—or failing to scope keys by `tenant_id`.
- **Failure Mode 3 (Forgotten Coverage):** Manual boilerplate is inevitably omitted on secondary endpoints (refunds, payout adjustments) and rarely tested under injected retry faults.

### Rejected: Option B — Distributed 2PC / XA
- **Failure Mode 1 (External Incompatibility):** Third-party SaaS APIs, banks, and webhooks do not implement XA prepare/commit protocols.
- **Failure Mode 2 (Coordinator Blocking):** Under FLP/CAP partitions, a crashed 2PC coordinator leaves database rows indefinitely locked.

### Rejected: Naive Outbox Pollers (Resetting Timed-Out `DISPATCHING` Rows to `PENDING`)
- **Failure Mode 1 (Split-Brain Duplicate Wire Transfer):** If Worker A stalls during a GC pause while dispatching an `OpaqueNonIdempotentE2` wire transfer and Worker B resets the row to `PENDING`, both workers execute the transfer.
- **Failure Mode 2 (Noisy-Neighbor Starvation & Outage Churn):** FIFO outbox polling allows one tenant's 50,000-row spike (or a tenant's `401`/`429` revoked API key) to starve all other tenants or hammer Postgres with futile retries.

## Locked Decision

1. **First-Class Idempotent Transactions (M32 Stripe Principal Lock):**
   - `with Db.tx(idempotency: cmd.key) { ... }` atomically checks and inserts `(tenant_id, key, req_blake3, resp_cbor)` in `gift_idempotency` inside the **exact same ACID transaction** as the domain state update and `e2_outbox` enqueue.
   - Identical `req_blake3` deterministically replays cached `resp_cbor`; differing `req_blake3` fails closed with **`HTTP 409 PayloadMismatch`**.
   - Static lint **`W-IDEMP-MISSING`** warns on mutating monetary endpoints lacking `idempotency:`; `simulate` automatically injects duplicate-retry faults to verify idempotency.
2. **Single-TX Enqueue & Pre-Send `DISPATCHING(epoch, fence_token)` Fence:**
   - Domain state mutation and `e2_outbox` row insertion (`PENDING`) commit atomically in one `Db.Tx`.
   - Before any socket write, the dispatcher atomically claims and persists `DISPATCHING(epoch, fence_token)` using a monotonic storage **`FencingToken`** (`BIGSERIAL` / Raft term+index) paired with `CLOCK_BOOTTIME` adaptive leases.
   - Completion ACKs require fenced CAS (`WHERE id = $1 AND fence_token = $2`), defeating zombie workers.
   - During `SIGTERM` Phase 4 drain or lease expiry, timed-out `DISPATCHING` rows are **NEVER** blindly reset to `PENDING`.
3. **3-Tier Honest E2 Outbox Classification:**
   - **`IdempotentE2`**: Transmits `Idempotency-Key: <workflow_id>:<epoch>:<step_seq>`; safe for automatic retry on `DISPATCHING` recovery.
   - **`ReconcilableE2`**: Lacks upstream `Idempotency-Key` but exposes `reconcile(client_ref)`; `DISPATCHING` recovery **must** invoke `reconcile` first and retries ONLY if `NotFound`.
   - **`OpaqueNonIdempotentE2`**: Neither idempotent nor reconcilable; Zone A enforces strict **At-Most-Once**—`DISPATCHING` recovery halts into `AMBIGUOUS_HALT` for audited operator resolution (`gift ops resolve-halt`). Combined with `IdempotentE2`/`ReconcilableE2` reconciliation, this drives `AMBIGUOUS_HALT` incidence to `<0.1%`.
4. **Symmetric Transactional Event Mesh (`std.events`, M27 Track 4):**
   - Inbound events deduplicate via `event_inbox` (`INSERT ... ON CONFLICT DO NOTHING`) inside the **exact same `Db.Tx`** as `core_m0::step`, backed by Class 1 law `inbox_retention_multiplier >= 2 * broker_topic_retention_secs`.
   - Envelopes use CloudEvents 1.0 + `GFCBOR1` + `GFCAS2` claim-check (`> 4 KiB`), with `SchemaGate` routing poison pills to a non-blocking typed DLT and `OrderMode::PerPartition | PerKey` enforcing contiguous `WatermarkTracker` commits over wheel-first `rdkafka`/`async-nats`/`aws-sdk-sqs` (mirrored in `SimEventBus` DST).
5. **Multi-Tenant Fairness, 2-Tier Circuit Breakers & Law #5 Multi-Region Primitives:**
   - **DRR Fairness & Bulkheads:** Outbox claimers use Deficit Round-Robin (`max_single_tenant_worker_share = 0.50`) + `[limits.outbox]` caps (`max_pending_per_tenant_endpoint = 5_000`, `max_pending_global = 50_000`, `max_attempts = 24`, `max_age_secs = 21_600`, cold `e2_dlq`).
   - **2-Tier Circuit Breaker:** `401`/`403`/`429` trip **tenant-scoped** breakers only (never poisoning other tenants); `5xx`/timeouts trip endpoint breakers with zero-churn outage parking; `HalfOpen` probes **never** dispatch `OpaqueNonIdempotentE2`.
   - **Multi-Region Law #5 Mitigation:** CALM monotone lattices + **`EscrowQuota`** (bounded local reservation quotas preserving global conservation at 0 WAN RTT for ~99.5% of traffic) + **`LocalHome<R>`** primary-region single-writer sharding.

## Formal / Practical Consequences

- **Formal Guarantees:** M22 Track 6 proves linearizable single-TX outbox/inbox semantics under crash-restart and zombie-worker fencing; Law #5 boundaries are explicitly typed rather than hidden behind broken "exactly-once" marketing claims.
- **Operational & Performance Consequences:** Eliminates dual-write drift and double-charge retry bugs across every monetary endpoint; DRR + 2-tier breakers prevent single-tenant outages from cascading across shared worker pools.
- **Trade-offs & Residual Boundaries:** `OpaqueNonIdempotentE2` crashes cannot be resolved by software alone (Two Generals impossibility); Gift makes this residual risk explicit via `AMBIGUOUS_HALT` and fenced `gift ops resolve-halt` audit runbooks.

## Cross-References

- **Related ADRs:** ADR-029 (`PersistedCps<S>` & `fence_token`), ADR-031 (Idempotency Lattice & Laws R3–R5/R7), ADR-032 (`TenantCap` & `SystemCap.scope_tenant()`), ADR-036 (`SIGTERM` Phase 4 & `std.reconcile`).
- **Spec Documents:** `06_DISTRIBUTED_RUNTIME_AND_BACKEND_PRIMITIVES.md`, `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Law #5), `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 10 #6 Stripe Principal), `APPENDIX_B_GIFT_TOML_LIMITS.toml`.

---

# ADR-034: 1M-Account Sharded Aggregates (`step_slice` + Ascending Lock + Separation-Logic Frame Rule) & 3-Tier `#N` Wire Tags + Local `wire_name` BLAKE3 Hash (`schema.lock`) + `spec unique` SQL Materialization

- **Status:** Locked (v1.0 Frozen)
- **Origin Milestones:** M24 Track 3 (1M+ Accounts vs. 64 KiB Cap), M25 Tracks 4 & 5 (N-1/N+1 Online Schema Evolution & `@inductive_agg`/`RelPlan`/DBSP), M26 Track 1 (`DIRTY_WORDS = W.div_ceil(64)`), M27 Track 1 (`GFI1 v2` `SCHEMA_WIRE_MANIFEST`), M30 Tracks 3 & 4 (Persistent `design` Auto-Slices & 3-Tier `#N` Tags), M32 Tracks 4 & 10 (Unified `|>` Queries & Rich Hickey Wire/SQL Critique).
- **Scope / Layers:** Zone A (`core_m0` `step_slice`), Zone B (`dist_m2` Auto-Slices), Zone C (`sqlx`/`sea-query` DDL & Indexes), L3 Wire/Schema Manifest.

## Context

Two structural barriers threaten any formally verified stateful language when scaled to real production databases:
1. **The Million-Account Scaling Wall:** Zone A's `core_m0` enforces bounded zero-`alloc` state (`max_state_bytes = 65_536` default) so Tier 1 SMT proofs complete in `<5ms` and stack bounds stay provable. A real ledger holds 1M+ accounts and 10M+ orders—impossible to fit in a single 64 KiB aggregate—yet atomic multi-account transfers (`from -> to`) still require deadlock-free locking and global `@conservation` proofs.
2. **The Schema-Evolution & Opaque-Blob Wall (Rich Hickey M32 Critique):**
   - Because Gift deleted `module` declarations (making file path = module path), hashing `wire_schema_id` (which included the module path) into Tier 2 per-field wire hashes created a **module-move bomb**: moving `account.gift` to `ledger/account.gift` silently altered every field's wire hash and bricked production DB rows.
   - Storing entity state exclusively as opaque `state_cbor BYTEA` prevented SQL `UNIQUE` constraints, secondary indexes, and 3 AM SQL operational inspection.

## Considered Options

1. **Option A — Monolithic In-Memory Aggregate or Unordered Row Locks + `SERIALIZABLE` Retries.**
2. **Option B — Mandatory Protobuf `1:` Prefix Tags Everywhere + Module-Qualified Field Hashes + Pure Opaque `BYTEA` Storage.**
3. **Option C — 3-Pattern Sharded Aggregates (`step_slice` + Ascending Lock + Separation-Logic Frame Rule) + 3-Tier `#N` Wire Tags with Local `wire_name` BLAKE3 Hash (`schema.lock`) + Auto-Materialized `spec unique` / Index SQL Columns + N-1/N+1 Lenses (Locked).**

## Rejected Alternatives & Exact Failure Modes

### Rejected: Option A — Monolithic Aggregate / Unordered Locking
- **Failure Mode 1 (OOM & Contention Collapse):** Loading 1M accounts into one aggregate destroys zero-`alloc` guarantees and serializes every tenant's traffic on a single lock.
- **Failure Mode 2 (AB-BA Deadlocks):** Locking `from` then `to` in argument order deadlocks immediately under concurrent bidirectional transfers (`A -> B` and `B -> A`).
- **Failure Mode 3 (`OFFSET` Pagination Collapse):** Allowing SQL `OFFSET` on 10M-row tables causes $O(N)$ scans and skipped/duplicate rows under concurrent writes.

### Rejected: Option B — Mandatory `1:` Prefix Tags, Path-Coupled Hashes & Opaque `BYTEA`
- **Failure Mode 1 (Module-Move Wire Bomb):** Coupling per-field wire hashes to file paths turns harmless directory refactoring into silent production deserialization corruption.
- **Failure Mode 2 (3 AM SQL Blindness & Missing Uniqueness):** Pure `state_cbor BYTEA` cannot enforce database-level uniqueness (`email`, `external_ref`) or serve indexed queries (`WHERE state_tag = Paid`) without full-table scans.
- **Failure Mode 3 (Syntax Noise):** Mandatory `1:` prefixes on ephemeral internal structs bloat 90% of domain types with wire-format ceremony (D12).

## Locked Decision

### 1. 3-Pattern Million-Account Sharded Architecture
- **Pattern A (Horizontal Row Sharding):** `design Account(id: AccountId) in Db` persists each entity independently (~448B/row) with Postgres `FORCE ROW LEVEL SECURITY` and typestate `state_tag SMALLINT NOT NULL` indexed on `(tenant_id, state_tag, updated_at)`. `in Db` remains a pure swappable algebraic effect (`PgDb`, `SqliteDb`, `FdbDb`, `MemDb`).
- **Pattern B (Bounded Working-Set `step_slice` + Separation-Logic Frame Rule):**
  - Multi-entity transitions (`on transfer(from: Account, to: Account, amt: Money<Usd>)`) lower automatically to the uniform 5-arg `core_m0` entrypoint:
    `step_slice(&WorkingSet<K,V,W>, &Event, &StepCtx, OneShotLease<StepCap>, &mut SliceScratch<K,V,W,DIRTY_WORDS,MAX_OUTBOX>)`
    where `DIRTY_WORDS = W.div_ceil(64)` (removing the legacy hardcoded `u32` ceiling per M26 Track 1).
  - **Deadlock-Free Locking & Batched Write-Back:** Auto-generates `ORDER BY entity_id ASC FOR UPDATE` (total key order eliminates AB-BA deadlocks) and writes back ONLY modified rows via batched `UNNEST` using the `dirty_mask`.
  - **Separation-Logic Frame Rule:** Because `step_slice` touches only the $W$ keys in `WorkingSet`, the global ledger sum decomposes as $\Sigma_{\text{global}} = \Sigma_{\text{slice}} + F_{\text{unchanged}}$. Tier 1 SMT proves global `@conservation` in `<0.5ms` over just $W$ keys!
  - **Cross-Shard & Hot-Account Escapes:** Cross-physical-shard transfers lower to 2-Phase Escrow Sagas; hot fee/treasury accounts use 64-way sub-account sharding; batches exceeding `W` emit `E-SLICE-EXCEEDS-W16` guiding engineers to chunked `Durable` jobs.
- **Pattern C (CQRS Projections, Unified `|>` Queries & Keyset Pagination):**
  - Zone B/C inline projections and DBSP materialized views return `StaleView<T>` (taint-banned from Zone A redlines/E2).
  - Mandatory keyset seek pagination (**`E-DB-UNBOUNDED-QUERY`** statically bans `OFFSET`).
  - M32 Track 4 `P3.5` pure-predicate quotation (`RelPlan<Row, B>`) compiles ONE zero-string `|>` query syntax (`GroupedQuery<Key, Row, B>` making SQL `GROUP BY` errors unrepresentable) to Postgres (`sqlx`/`sea-query`), DuckDB Arrow/Parquet, Tantivy, and Zone A `BoundedFold`.

### 2. 3-Tier `#N` Wire Tags & Rich Hickey M32 Evolution Lock
- **Tier 1 (Ephemeral Types):** Zero wire tags required.
- **Tier 2 (Auto-Hashed Persistent Fields — Decoupled from File Paths):** Per-field wire IDs hash **local `wire_name` ONLY**:
  `BLAKE3("GIFT:FIELD:V2\0" || wire_name)`
  Top-level `wire_schema_id` is pinned in **`schema.lock`** (or via explicit `design Account as "AccountV1"`). Silent renames or unrecorded file moves fail CI with **`E-WIRE-SCHEMA-DRIFT`**, ensuring refactoring directories can NEVER brick production DB rows.
- **Tier 3 (Explicit Compact Wire Tags):** Opt-in trailing `#N` tags plus permanent `#N: _` tombstones (D12; Zero Column Alignment Law for $O(1)$ diff locality).
- **Rolling N-1/N+1 Online Schema Evolution (M25 Track 4):**
  - `UnknownFieldsTail` preserves unrecognized fields across N-1/N+1 rolling nodes.
  - SMT-proven bidirectional `@schema_lens` (`GetPut`/`PutGet` + `guard_while_rolling`), `gift check --compat`, 3-phase zero-lock online DDL generator, and partial-index `SKIP LOCKED` background backfills.
  - `GFI1 v2` (208B header) embeds 5th section `0x0005 SCHEMA_WIRE_MANIFEST` with `SchemaCompatHash([u8; 32])` (SHA-256) and 12B `GCB1` frame prefix `schema_fp64: u64` (HC-04).

### 3. Auto-Materialized Indexed SQL Columns (Rich Hickey M32 Lock)
- Any field referenced in `spec unique` or declared in `gift.toml [storage.<Design>.indexes]` is **automatically materialized** as a native indexed SQL column updated atomically alongside `state_cbor` in the same `INSERT`/`UPDATE`. This delivers native database uniqueness enforcement, index-backed lookups, and effortless 3 AM SQL inspection without ORM boilerplate.

## Formal / Practical Consequences

- **Formal Guarantees:** Deadlock-free multi-entity locking (total ascending key order), global `@conservation` over 1M+ accounts proven in `<0.5ms` via Separation Logic Frame Rule, and zero silent wire-hash drift across directory refactors (`schema.lock` + `E-WIRE-SCHEMA-DRIFT`).
- **Operational & Performance Consequences:** Zero-`alloc` `step_slice` executes in microseconds; batched `UNNEST` minimizes DB round-trips; materialized `spec unique` and `state_tag` columns provide full SQL index performance and operational visibility.
- **Trade-offs & Residual Boundaries:** Strict single-TX `step_slice` is bounded to a single physical database shard and `W` working-set keys; cross-shard invariants transition explicitly to 2-Phase Escrow Sagas or `EscrowQuota`.

## Cross-References

- **Related ADRs:** ADR-032 (`FORCE RLS` & `TenantCap`), ADR-033 (`Db.tx` & `EscrowQuota`), ADR-035 (`std.bitemporal` & `GFCAS2`), ADR-036 (`gift bindgen` `X-Gift-Schema-FP`).
- **Spec Documents:** `04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `06_DISTRIBUTED_RUNTIME_AND_BACKEND_PRIMITIVES.md`, `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Tracks 3, 4 & Track 10 #4 Hickey).

---

# ADR-035: `std.bitemporal` + `GFENV1` GDPR Crypto-Shredding + `GFCAS2` 50GB Streaming Checkpoints

- **Status:** Locked (v1.0 Frozen)
- **Origin Milestones:** M25 Track 3 (`>16 MiB` Backpressured Streaming & `GFCAS2` Merkle `CasStreamRef`), M26 Track 3 (`std.bitemporal` & `GFENV1`/`GFSHRED1` Crypto-Shredding), M26 Track 8 (`std.reconcile` 50GB+ External Sort-Merge), M27 Track 7 (Dual-Lane CDC & Anti-Resurrection LSN Fence).
- **Scope / Layers:** Zone B (`dist_m2` `std.stream`, `std.bitemporal`, `std.audit`), Zone C (`app_host` `aws-lc-rs`, `pgoutput`/Debezium, DuckDB/Parquet, Object Storage).

## Context

Enterprise and financial systems must reconcile three seemingly incompatible requirements:
1. **Immutable Financial Auditability (SOX / PCI-DSS / Basel):** Ledgers must support bi-temporal queries ("what was true on Jan 15 according to what we knew on Jan 20?") and tamper-evident cryptographic hash chains (`GFAUDIT1`) where historical records are never mutated or deleted.
2. **Provable Right to Erasure (GDPR Art. 17 / CCPA):** Personal Identifiable Information (PII) must be irreversibly erased on subject request—not just in primary Postgres tables, but across audit logs, CDC pipelines, search indexes, OLAP Parquet lakes, and cold point-in-time recovery (PITR) backups.
3. **Massive Streaming Payloads (`50 GB+`):** Bank reconciliation files (ISO 20022 `camt.053`, `mt940`, CSV) and analytical exports routinely reach `50 GB+`, far exceeding `max_cbor_bytes` (`16 MiB`) and `max_cps_frame_bytes` (`256 KiB`), and must process in $O(1)$ RAM with crash-resumable checkpoints.

## Considered Options

1. **Option A — In-Place `UPDATE`/`DELETE` + Full-Archive Rewriting on GDPR Request + In-Memory Payload Buffering.**
2. **Option B — Unencrypted PII in Primary DB + Manual Scrub Scripts per Downstream Sink.**
3. **Option C — Append-Only `std.bitemporal` + 3-Layer `GFENV1` Subject-Key Crypto-Shredding (`GFSHRED1` + Anti-Resurrection LSN Fence) + `std.stream` & `GFCAS2` Merkle 50GB+ Resumable Checkpoints (Locked).**

## Rejected Alternatives & Exact Failure Modes

### Rejected: Option A — In-Place `UPDATE`/`DELETE` & Archive Rewriting
- **Failure Mode 1 (Audit Chain Destruction):** Mutating or deleting historical rows breaks `BLAKE3` audit hash chains (`GFAUDIT1`) and destroys bi-temporal restatement capability, failing financial compliance audits.
- **Failure Mode 2 (Terabyte Write Amplification & WORM Incompatibility):** Rewriting immutable S3/GCS WORM backups and Parquet archives for every GDPR request is operationally infeasible and cost-prohibitive.
- **Failure Mode 3 (OOMKills & Restart-from-Zero):** Buffering a 50 GB bank statement in RAM OOMKills pods; crashing at GB 37.4 without checkpoints wastes hours re-processing from byte 0.

### Rejected: Option B — Manual Per-Sink Scrub Scripts
- **Failure Mode 1 (Backup Resurrection Bug):** Even if a scrub script deletes PII from Postgres, Search, and DuckDB, restoring a 7-day-old `pgBackRest` PITR backup silently resurrects erased customer PII.
- **Failure Mode 2 (CDC Race Conditions):** An in-flight Debezium/`pgoutput` event replayed after a search index delete silently re-inserts erased PII into `tantivy`/`meilisearch`.

## Locked Decision

1. **Append-Only Bi-Temporal Storage (`std.bitemporal`):**
   - `BiTemporalLog<T>` tracks orthogonal `valid_time` and `system_time` backed by Postgres `tstzrange` and `WITHOUT OVERLAPS` exclusion constraints.
   - Corrections append reversing/adjusting entries rather than overwriting history, preserving 100% immutability for `AuditChain<E>` (`GFAUDIT1`, BLAKE3 hash chain).
2. **3-Layer `GFENV1` GDPR Crypto-Shredding & Anti-Resurrection Fence (`std.audit` + `std.cdc`):**
   - **Static PII Taint:** `Pii<T, Subject, Purpose>` must be sealed into `SealedPii<T, Subject, Purpose>` before persistence or logging.
   - **3-Tier Envelope Hierarchy (`GFENV1`):** Master KEK (HSM/KMS) wraps Tenant/Retention Key, which wraps **`SubjectDEK(subject_id, retention_class)`**. Ciphertext uses wheel-first AEAD (`aws-lc-rs` AES-256-GCM-SIV or `chacha20poly1305` XChaCha20Poly1305).
   - **$O(1)$ Cryptographic Erasure:** Deleting `SubjectDEK` renders all ciphertext for that subject permanently undecipherable across Postgres, `GFAUDIT1`, `GFCAS2` blobs, Parquet lakes, and cold backups in $O(1)$ time while **100% preserving every `BLAKE3` audit hash chain and Merkle root**.
   - **Signed Erasure Cert & 4-Part Dual-Lane CDC Propagation:** Erasure emits a signed **`GFSHRED1`** certificate stored in WORM storage. Dual-lane CDC (`e2_outbox` + Debezium/`pgoutput`) propagates 4-part `GFSHRED1` tombstones to search (`tantivy`/`meilisearch-sdk`/`opensearch`) and OLAP (`duckdb`/`clickhouse`/`feldera/dbsp`) guarded by an **anti-resurrection LSN fence** so stale CDC messages can never re-index shredded subjects.
3. **`std.stream` + `GFCAS2` Merkle 50GB+ Resumable Checkpoints:**
   - **Zero-Keyword Bounded Pull-Streams:** `std.stream` uses `effect Yield<T>` over bounded ring buffers with `R-Stream-Affine-Drop` ensuring deterministic resource cleanup.
   - **`GFCAS2` Merkle `CasStreamRef`:** Blobs `> 4 KiB` (up to `50 GB+`) are chunked into a BLAKE3 Merkle tree (`GFCAS2`); a 50 GB file requires only a **3-level Merkle tree** and $O(1)$ worker RAM, passing a compact `CasStreamRef` through `PersistedCps<S>` and `GFCBOR1` envelopes.
   - **64 MiB Resumable Checkpoints:** `StreamCheckpoint` persists progress every `stream_checkpoint_stride_bytes = 67_108_864` (64 MiB default in `gift.toml [limits.durable]`). A pod crash at GB 37.4 during a 50 GB `std.reconcile` (`csv`/`quick-xml` ISO 20022 `camt.053`/`mt940` external sort-merge) resumes deterministically at GB 37.0 with zero re-reading.

## Formal / Practical Consequences

- **Formal Guarantees:** Simultaneous satisfaction of immutable cryptographic auditability (`GFAUDIT1` hash chains intact) and $O(1)$ provable GDPR erasure (`GFSHRED1`), plus $O(1)$ bounded RAM for arbitrarily large `50 GB+` streams.
- **Operational & Performance Consequences:** Zero archive rewrites on GDPR deletion; zero backup PII resurrection when paired with ADR-036's Stage 1 PITR shred replay; `GFCAS2` Arrow/Parquet integration lets DuckDB run OLAP queries directly over content-addressed blobs returning `StaleView<Untrusted<T>>`.
- **Trade-offs & Residual Boundaries:** Key-management hygiene for `SubjectDEK` storage is critical (a leaked backup of the key table without WORM `GFSHRED1` replay would compromise erasure); ADR-036's fail-closed 3-stage PITR gate (`PENDING_SHRED_REPLAY`) closes this operational loop.

## Cross-References

- **Related ADRs:** ADR-029 (`PersistedCps<S>` `CasRef`), ADR-033 (`std.events` claim-check), ADR-036 (`gift ops` 3-Stage GDPR-Safe PITR Restore & `std.reconcile`).
- **Spec Documents:** `04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `06_DISTRIBUTED_RUNTIME_AND_BACKEND_PRIMITIVES.md`, `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Law #3), `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md`, `APPENDIX_B_GIFT_TOML_LIMITS.toml`.

---

# ADR-036: `std.ai` Zone C->A->B Airlock (`Untrusted<AgentProposal>`) + `GFTREC01` Production Flight Recorder (`gift replay`) + `gift ops` Day-2 SRE

- **Status:** Locked (v1.0 Frozen)
- **Origin Milestones:** M20 (Config/Secrets & 5-Phase `SIGTERM` Shutdown), M24 Track 4 (`TraceCtx`, `ObsSafe`, `BoundedCardinality`, `GFTREC01` & `gift replay`), M26 Tracks 4 & 8 (`std.ai` Airlock & Law #3 Oracle Drift), M27 Tracks 9 & 10 (`gift ops` Day-2 SRE & 4-Stage Strangler Fig), M32 Track 10 (Stripe Principal Lock — 14-Day `W-SPEC-TRUST-EXPIRING-SOON` & `--emergency-hotfix`).
- **Scope / Layers:** Zone C (`app_host` `std.ai`, `Observe`, `control_plane_rt`), Zone A (`core_m0` policy airlock), Zone B (`PersistedCps<S>` HITL & `std.reconcile`), L5 CLI/SRE (`gift replay`, `gift debug`, `gift ops`).

## Context

Even a formally verified domain core fails in production if three Day-2 operational surfaces are neglected:
1. **Write-Capable AI Agents:** Modern backends embed LLM agents (`reqwest`, MCP via `rmcp`, RAG via `pgvector`/`qdrant`) to triage refunds, approve invoices, or execute support workflows. Giving an LLM direct tool-call access to write APIs turns any indirect prompt injection into an immediate financial breach.
2. **Unreproducible Distributed Production Bugs:** Text logs and distributed traces rarely capture the exact interleaving of clocks, external API payloads, and state transitions needed to reproduce a 3 AM Heisenbug—while naive logging leaks `Secret<T>`/PII and triggers Prometheus cardinality explosions.
3. **Day-2 Kubernetes & Incident Operations:** Generic containers, uncoordinated `SIGTERM` kills, uncalibrated autoscalers, naive `pgBackRest` PITR restores (resurrecting GDPR-shredded keys and replaying in-flight `DISPATCHING` rows), and rigid CI proof deadlines during a 3 AM outage all degrade availability below 99.995% SLA.

## Considered Options

1. **Option A — Direct LLM Function-Calling + Text/APM Logging + Generic K8s Deployment & Raw `pg_restore`.**
2. **Option B — Prompt-Engineered LLM Guardrails + Staging Environment Reproduction + Manual Runbooks.**
3. **Option C — Structural Zone C->A->B Airlock (`std.ai` `Untrusted<AgentProposal>`) + `GFTREC01` Production Flight Recorder (`gift replay`) + `gift ops` 99.995% Day-2 SRE & 4-Stage Strangler Fig (Locked).**

## Rejected Alternatives & Exact Failure Modes

### Rejected: Option A — Direct LLM Tool Calls & Generic Ops
- **Failure Mode 1 (Indirect Prompt Injection Breach):** Malicious text inside a customer support email or retrieved RAG chunk hijacks the LLM into calling `issue_refund($50,000)` directly, bypassing conservation, budget limits, and human approval.
- **Failure Mode 2 (Secret Leaks & Cardinality OOMs):** Logging arbitrary structs dumps `Secret<T>` API keys into Datadog/ELK; attaching unbounded `user_id` or `order_id` labels to Prometheus metrics OOMs the metrics collector.
- **Failure Mode 3 (PITR PII Resurrection & Duplicate Payments):** Restoring a backup directly to `ready` resurrects erased `SubjectDEK`s (GDPR violation) and allows workers to re-dispatch `DISPATCHING` outbox rows (double payments).
- **Failure Mode 4 (PgBouncer Saturation under KEDA):** Scaling pods on CPU/queue depth without deriving `maxReplicaCount` from PgBouncer pool capacity crashes Postgres during traffic spikes.

### Rejected: Option B — Prompt-Only Guardrails & Hard-Blocked 3 AM Hotfixes
- **Failure Mode 1 (Probabilistic Security):** System-prompt instructions ("never refund over $500") are probabilistic and routinely defeated by adversarial inputs; security invariants must be enforced deterministically in Zone A.
- **Failure Mode 2 (Incident Gridlock):** Hard-failing a 3 AM security hotfix build because an unrelated `by trust(..., expires: ...)` clause expired yesterday incentivizes engineers to disable verification entirely.

## Locked Decision

### 1. `std.ai` Structural Zone C->A->B Airlock (M26 Track 4)
- **Tainted Ingress:** Every LLM output, MCP tool response (`rmcp`), and RAG/vector search hit (`pgvector`/`qdrant-client`, returning `StaleView<Untrusted<SearchHit>>`) enters Zone C strictly typed as **`Untrusted<AgentProposal>`** (Mode 3 IFC taint).
- **Zone A Deterministic Policy Gate:** `Untrusted<AgentProposal>` cannot invoke any `E2` side effect. It must pass through a Zone A (`core_m0`) verifier enforcing SMT-proven `@conservation` / `Money<C>` budget caps, RBAC/ABAC `AuthzProof`, and threshold-based Human-in-the-Loop (HITL) escalation via Zone B `PersistedCps<S>`.
- **Verified Egress:** Only after Zone A mints `PolicyVerified` can Zone B enqueue an `E2.Outbox` action.
- **Zero-Cost Prompt-Injection DST:** `SimLlm` + `GFTREC01` lets teams replay adversarial prompt-injection suites deterministically inside Tier 2 DST in milliseconds.

### 2. `GFTREC01` Production Flight Recorder, `Observe` Safety & `gift replay` (M24 Track 4)
- **Compile-Time Safe Observability:**
  - Explicit `TraceCtx` propagates through `CpsFrameHeader`, `e2_outbox`, and `CompensateFrame` (W3C `SpanLink`).
  - Sealed `ObsSafe` trait bans `Secret<T>` and unsealed `Pii` from logs/traces (**`E-OBS-SECRET-LEAK`**).
  - Compile-time **`BoundedCardinality`** enforces `max_series_per_metric = 1_024` (**`E-OBS-UNBOUNDED-CARDINALITY`**) over a lock-free power-of-two ring buffer (`ring_cap = 16_384`).
- **One-Command Production Replay (`GFTREC01`):**
  - `GFTREC01` (`*.gftr`, BLAKE3-hashed) captures ingress commands, `StepCtx`, external oracle responses, and `FlightScrub` keyed-BLAKE3 PII pseudonymization.
  - **`gift replay incident.gftr`** replays the exact production failure locally in Tier 2 DST (**`E-RPL-DIVERGENCE`** on any behavioral mismatch); **`gift replay --shadow-live`** + `jsonschema`/`openapiv3` ingress canaries + `pact_consumer` detect Law #3 external oracle drift.
  - **`GFTSPAN2`** debug symbol tables power DAP **`gift debug --replay`** time-travel debugging and **`gift symbolicate`** without exposing raw `_sN`/`.rs` internals.

### 3. `gift ops` Cloud-Native Day-2 SRE (99.995% SLA, M20 + M27 Track 9 + M32 Track 10)
- **Reproducible Distroless Packaging:** Static `musl` binary (`rust-toolchain = "1.90.0"`, `SOURCE_DATE_EPOCH=0`, `CARGO_INCREMENTAL=0`, `aws-lc-rs`+`rustls`) in `gcr.io/distroless/static-debian12:nonroot` (~10–25 MB, zero shell, read-only rootfs). `GFTSPAN2` + CycloneDX SBOM attach as Cosign-signed OCI 1.1 referrers. Verified via `gift build --verify-repro`.
- **Isolated Control Plane (`control_plane_rt :9090`):** Dedicated runtime prevents data-plane saturation from starving probes: `/livez` (`CLOCK_BOOTTIME` watchdog, stays `200` during drain), `/readyz` (4-gate check: `config && schema_epoch && recovery_gate == OPEN && !is_draining`), Prometheus `/metrics`, and OTLP push.
- **5-Phase `SIGTERM` Graceful Shutdown (`ShutdownCoordinator`, default `25_000ms`):**
  - Enforces Class 1 law `k8s_grace >= pre_stop (5s) + ceil(shutdown_grace_ms) + buffer (10s)`.
  - Phase 1 Ingress Fence (`0ms`, `/readyz -> 503`, pause claimers) -> Phase 2 Drain HTTP + `!CPS Db.Tx` + MPST `CancelSignal` (`40%`) -> Phase 3 `PersistedCps` checkpoint & release worker lease `owner = NULL` (`30%`) -> Phase 4 Water-filling `E2` `DISPATCHING` CAS settlement without ever resetting timed-out rows to `PENDING` (`20%`) -> Phase 5 `Observe` flush & pool close (`10%`, exit `0` clean or `124` grace expired). Tested via `DstHarness::inject_sigterm`.
- **Workload-Aware KEDA Autoscaling:** Scales on breaker-gated `e2_outbox` lag, DRR active-tenant queue depth, and `PersistedCps` runnable count, with `maxReplicaCount` dynamically derived from PgBouncer pool budget (`gift ops check-capacity`).
- **GDPR-Safe 3-Stage PITR Restore:** CloudNativePG/`pgBackRest` restores fail-closed with `gift_cluster_state.recovery_gate = 'PENDING_SHRED_REPLAY'` (`/readyz = 503`):
  1. `gift ops replay-shred-tombstones` (replays WORM `GFSHRED1` certs -> prevents backup PII resurrection).
  2. `gift ops verify-ledger --from-anchor --quarantine-pitr-dispatching` (verifies `GFAUDIT1` chain & quarantines ambiguous in-flight `DISPATCHING` rows).
  3. `gift ops open-cluster-gate` (transitions gate to `OPEN` -> `/readyz = 200`).
- **Chaos GameDays (`GD-01..GD-04`):** Chaos Mesh + `ChaosHook` strictly isolated to `SYNTHETIC_CANARY` tenants with a `<5s` customer-SLO dead-man's switch and automatic `GFTREC01` regression export.
- **Audited 3 AM Hotfix Escape Hatch (M32 Stripe Principal Lock):** 14-day pre-expiry warning **`W-SPEC-TRUST-EXPIRING-SOON`** plus audited **`gift build --emergency-hotfix --incident INC-...`**, which logs `TrustExpiredOverride` to `GFAUDIT1` without disabling any other `GFC1` proofs.
- **4-Stage Zero-Risk Strangler Fig Migration (M27 Track 10):**
  1. *Day 1 (Embedded Core):* 50–150 LOC Zone A rule embedded via Rust crate / Go `wazero` / Python wheel / JVM `Chicory` / TS `jco` (`<5s` flag rollback).
  2. *Week 2 (Shadow Mode):* Envoy/`tower` 100% async mirror into `ShadowRuntime` (forced `Db.Tx ROLLBACK`, blocked prod outbound URLs; gate: `0` divergences over `1,000,000` real requests).
  3. *Month 1 (Canary Cutover):* Consistent-hash `tenant_id` shift (`1% -> 10% -> 50% -> 100%`) on shared Postgres (`gift_sys` + `row_version` fencing + zero-drift `gift bindgen` SDKs enforcing `X-Gift-Schema-FP`, `<30s` rollback).
  4. *Quarter 1 (Verified Core):* Retire legacy shims, enforce CI `--strict --verify-repro`, `GFTREC01` regression corpus, and `std.reconcile` 3-way reconciliation.

## Formal / Practical Consequences

- **Formal Guarantees:** Prompt-injected LLMs are mathematically prevented by Mode 3 IFC (`Untrusted<AgentProposal>`) and Zone A SMT invariants from violating financial conservation or RBAC; PITR restores fail closed until GDPR shred tombstones and ledger integrity are verified.
- **Operational & Performance Consequences:** `GFTREC01` collapses multi-day Heisenbug investigations into single-command local DST replays; `~10–25 MB` distroless images reduce CVE surface and cold-start latency; 5-phase `SIGTERM` eliminates rolling-deploy dropped transactions and duplicate payments.
- **Trade-offs & Residual Boundaries:** `std.ai` cannot prevent an LLM from proposing a *policy-compliant but suboptimal* decision (e.g., approving a bad refund under the `$50` auto-approve cap); Gift's airlock bounds the blast radius deterministically and enforces HITL above configured thresholds.

## Cross-References

- **Related ADRs:** ADR-029 (`GSP2` & `CLOCK_BOOTTIME`), ADR-032 (`TenantCap` & `GFAUDIT1`), ADR-033 (`DISPATCHING` fence & `resolve-halt`), ADR-035 (`GFENV1`/`GFSHRED1` & `std.reconcile`).
- **Spec Documents:** `06_DISTRIBUTED_RUNTIME_AND_BACKEND_PRIMITIVES.md`, `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Laws #3–#5), `10_CLOUD_OPS_MULTITARGET_AND_MIGRATION.md`, `12_M32_GOD_TIER_REFINEMENTS_AND_HOSTILE_PANEL.md` (Track 10 #6), `APPENDIX_B_GIFT_TOML_LIMITS.toml`.

---

## Appendix: Part 4 Master Diagnostic, Wire-Format & Class 1 Law Index

### A.1 Compile-Time Diagnostics Locked in Part 4
| Diagnostic Code | ADR | Trigger & Enforced Invariant |
| :--- | :--- | :--- |
| `E-SEC-001` | ADR-029 | `Secret<T>` crossing a `PersistedCps<S>` yield boundary (`!Persist`) |
| `E-MVS-VAR-ESCAPE` / `E-MVS-PARALLEL-VAR-RACE` / `E-MEM-LINEAR-SPLIT` | ADR-030 | Escaping `var` capture or overlapping mutable ownership across `parallel`/`race` |
| `E-EFF-CPS-IN-NONCPS` | ADR-030, ADR-031 | `Retry`, `timeout`, `parallel`/`race`, or CPS yield nested inside `!CPS` `Db.tx` |
| `E-REC-RETRY-NON-IDEMPOTENT` / `E-REC-COMPENSATE-NON-IDEMPOTENT` | ADR-031 | `Retry` or `compensate` wrapping `OpaqueNonIdem` (Laws R3, R4) |
| `E-AUTH-UNCHECKED-ENDPOINT` / `E-AUTH-CROSS-TENANT-MIX` | ADR-032 | Unauthenticated endpoint or cross-tenant value mix |
| `E-EFF-SHADOWED-TENANT` / `E-EFF-TENANT-BRAND-MISMATCH` / `E-EFF-ROLE-ESCALATION` | ADR-032 | Nested `Tenant` handler (`Tenant ∉ Δ`), rank-2 brand `'t` escape, or contravariant role escalation |
| `W-IDEMP-MISSING` | ADR-033 | Mutating monetary endpoint omitting `with Db.tx(idempotency: ...)` |
| `E-WIRE-SCHEMA-DRIFT` | ADR-034 | Unrecorded rename or directory move breaking pinned `schema.lock` `wire_schema_id` |
| `E-SLICE-EXCEEDS-W16` / `E-DB-UNBOUNDED-QUERY` | ADR-034 | Oversized `step_slice` working set or SQL `OFFSET` pagination |
| `E-OBS-SECRET-LEAK` / `E-OBS-UNBOUNDED-CARDINALITY` | ADR-036 | `Secret<T>`/`Pii` in `Observe` or metric cardinality product `> max_series_per_metric` |
| `E-RPL-DIVERGENCE` | ADR-036 | Behavioral divergence during `gift replay incident.gftr` |
| `W-SPEC-TRUST-EXPIRING-SOON` | ADR-036 | `by trust` deadline within 14 days of expiration |

### A.2 Part 4 Binary Wire Formats & Cryptographic Split
- **SHA-256 (Wall 2 TCB + Offline Sysroot/Packs):** `GFI1 v2` (`0x0005 SCHEMA_WIRE_MANIFEST`, `SchemaCompatHash([u8; 32])`).
- **BLAKE3 (All Runtime, Persistence & Ops Formats):** `GSP2` (`PersistedCps<S>` snapshot ONLY), `GFTSPAN2` (debug/span symbols ONLY), `GFCBOR1` (RFC 8949 §4.2 CDE + CRC32C), `GFENV1` (`SealedPii` AEAD), `GFAUDIT1` (bi-temporal audit hash chain), `GFSHRED1` (GDPR erasure cert), `GFCAS2` (Merkle 50GB+ blobs), `GFTREC01` (`*.gftr` flight recorder), `gift.lock v2`, and Tier 2 per-field wire hash `BLAKE3("GIFT:FIELD:V2\0" || wire_name)`.

### A.3 Class 1 Physical / Mathematical Laws Governing Part 4 (`APPENDIX_B_GIFT_TOML_LIMITS.toml`)
1. `limits.codec.max_decode_depth > 3 * limits.durable.max_cps_recursion_depth` (ADR-029).
2. `limits.events.inbox_retention_multiplier >= 2 * broker_topic_retention_secs` (ADR-033).
3. `DIRTY_WORDS = W.div_ceil(64)` for `SliceScratch` (ADR-034).
4. `limits.observe.ring_cap` is a power of two and `>= 64` (ADR-036).
5. `k8s_termination_grace_secs >= pre_stop_secs + ceil(shutdown_grace_ms / 1000) + shutdown_safety_buffer_secs` (ADR-036).
