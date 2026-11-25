# 88. Gift v1.0 Class A25 Lock: Structured Concurrency Cancellation Safety, Cleanup Guarantees & Timeout Contract

> **Milestone:** M41 — Pure Design Specification Only (Zero Rust Implementation)  
> **Problem Solved:** **v1.0 Irreversible Class A25** — Structured Concurrency Cancellation Safety, Cooperative Cancellation Point Law, 4-Way Outcome Cleanup Guarantees (`defer` / `on_err` / `compensate`), Masked Bounded Cleanup, Exact `parallel` / `race` / `timeout` Cancellation Propagation & Structured Tree Join, and Static `E-CONC-NON-CANCEL-SAFE` Verification  
> **Audit Rubric:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`)  
> **Normative Upstream Dependencies:**  
> - `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` (Core $\lambda_{\text{Gift}}$ v2 small-step semantics, 4-Way Outcome Lattice `Ok ⊑ Fail ⊑ Cancel ⊑ Halt`, 8 Recovery Laws `R1`–`R8`)  
> - `39_AUDIT_STATIC_SEMANTICS_TYPING_AND_INFERENCE_RULES.md` (Bidirectional typing, effect/error row discipline, `!CPS` barriers)  
> - `41_AUDIT_OWNERSHIP_TYPESTATE_CPS_AND_RECOVERY_RULES.md` (MVS-2A linear witness uniqueness, `StaleView<D<S>>`, `R1`–`R8` under ACI error unions, `E-REC-CATCH-HALT`)  
> - `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (`gift.diag.v1` JSON schema & 8-prefix diagnostic taxonomy)  
> - `51_RUNTIME_SCHEDULER_STRUCTURED_CONCURRENCY_AND_DST_ENGINE.md` (`NurseryScope`, `EventPQ` priority order `P_CANCEL(0) < P_COMPLETION(1) < P_TIMER(2) < P_SPAWN(3) < P_POOL_WAKE(4)`, Timeout Fairness Rule `TF-1`, `GFTREC01`)  
> - `58_GSP2_WIRE_FRAME_POSTGRES_DDL_AND_TOMBSTONES.md` (`GSP2` 160-byte `CpsTenantHeader`, `CommittedOk -> Compensated` tombstones)  
> - `70_V1_LOCK_PERSISTED_CPS_PARALLEL_RACE_COMPENSATE_SOUNDNESS.md` (`GSP2` Branch Ledger, single-winner `race` CAS, `DrainingLosers`, crash-restart idempotence)  
> - `73_V1_LOCK_EVALUATION_ORDER_AND_SIDE_EFFECT_SEQUENCING.md` (Left-to-right call-by-value sequencing)  
> - `75_V1_LOCK_NEVER_TYPE_CONTROL_FLOW_AND_LABELED_LOOPS.md` (`Never` bottom type & diverging control flow)  
> - `81_V1_LOCK_FINAL_EBNF_SYNC_AND_COMPLETE_CLASS_A_MATRIX.md` (169-production frozen M40 Master EBNF)  
> **Surface & TCB Cost:** **+0 Global Keywords** (frozen at 30) · **+0 Contextual Keywords** (frozen at 37) · **+0 `@` Attributes** (0) · **+0 Top-Level Constructs** (7) · **+0 EBNF Productions** (169) · **+0 LOC Wall 2 (`gift-verifier`) TCB** ($\le 2{,}200$ LOC)

---

## 0. Executive Verdict: Why Class A25 Is a v1.0 Irreversible Lock

Cancellation semantics, cleanup execution guarantees, and structured concurrency join contracts sit at the foundation of every async runtime, durable workflow engine, and resource-owning library. Every mainstream language that left these rules underspecified at v1.0 paid an irreversible multi-year tax:

1. **Rust's `tokio::select!` Partial-Future-Drop Corruption & `async Drop` Impasse:** Because Rust models async tasks as pollable state machines whose cancellation is silent synchronous `Drop` at *any* `.await` point, `select!` can drop a half-completed future mid-protocol (discarding buffered bytes from a framed TCP stream, losing a channel permit, or leaving an external HTTP lock orphaned) while synchronous `Drop` cannot execute async teardown or database compensation. Every Rust library must manually document informal "cancel safety" caveats that the compiler never checks.
2. **Go's Unstructured Goroutine Leaks & Zombie Writes:** Go's `go f()` and `context.Context` are advisory; a timed-out `select` returns immediately to its caller while losing goroutines continue mutating shared state, holding DB connections, or issuing background zombie writes long after the parent request has returned.
3. **POSIX / JVM Asynchronous Thread Interruption:** Preemptively aborting pure computation mid-expression corrupts multi-field invariants, leaves data structures half-mutated, and makes deterministic replay (`DST`) impossible.

**Gift v1.0 Class A25 eliminates all three failure modes simultaneously by construction** through three locked, mutually reinforcing laws:

| A25 Pillar | Core Irreversible Guarantee | Enforcement Layer |
| :--- | :--- | :--- |
| **Pillar 1 — Cooperative Cancellation Point Law (`CCP-1..5`)** | Pure computation (100% of Zone A & all pure expressions/blocks in Zone B/C) is **never** preemptively cancelled; cancellation is observed **strictly** at explicit effect suspension, `PersistedCps`, `parallel`/`race`/`timeout`, or `checkpoint()` boundaries. | `P2.0` (`!CPS`), `P2.5` (`gift-memir`), `rt-prod` / `rt-sim` |
| **Pillar 2 — 4-Way Cleanup & Masked Budget Law (`CLN-1..4`, `MASK-1..5`)** | Exact execution matrix for `defer` (`Ok \| Fail \| Cancel`, never `Halt`), `on_err` (`Fail` only), and `compensate` (`Fail \| Cancel` in Saga/`PersistedCps`), with **masked, deterministically bounded cancellation** during cleanup so teardown cannot be half-aborted. | `P2.0` / `P2.5` / `P3.0`, `rt-prod` / `rt-sim`, `gift.toml [limits.*]` |
| **Pillar 3 — Structured Tree Join & `E-CONC-NON-CANCEL-SAFE` (`TREE-JOIN-1..4`)** | Parent scopes (`parallel`, `race`, `timeout`, `Conc.pool`, `Durable.fanout_bounded`) **never** exit until 100% of child branches finish masked cleanup (zero orphans, zero zombie writes); linear/one-shot resources held across `race` loser `CancelPoint`s are statically verified via `E-CONC-NON-CANCEL-SAFE`. | `P2.5` (`gift-memir` liveness + `CancelSafe`), `NurseryScope` / `GSP2` Branch Ledger |

---

## 1. Pillar 1: The Cooperative Cancellation Point Law (`CCP-1..CCP-5`)

### 1.1 Fundamental Non-Preemption Axiom

> **Law `CCP-1` (Absolute Pure-Code Non-Preemption):**  
> No pure expression, pure function call, pattern match, arithmetic operation, collection update, record/struct field mutation, or `!CPS` critical section (including `with Db.tx(...)`) may **ever** be preemptively cancelled mid-evaluation.
> - **Zone A (`core_m0`):** Contains **zero** cancellation points. Every Zone A transition runs to total completion within its static stack and fuel bounds.
> - **Pure Zone B & Zone C:** Any expression $e$ whose inferred effect row $\varepsilon$ contains neither `Conc`, `Durable`, nor any async-suspending I/O effect (`Net`, `Fs`, `Clock`, `Process`, `ExternAsync`) has **zero** cancellation points.

### 1.2 Exhaustive Enumeration of Legal Cancellation Points (`CancelPoint`)

A task or workflow branch may observe a pending `Cancel(tid, reason)` signal **if and only if** control reaches one of the **four** statically enumerated `CancelPoint` sites in `CirBody`:

| `CancelPoint` Class | Exact Surface / IR Construct | Zone | Pre-Suspension Check | Post-Suspension / Resume Check |
| :--- | :--- | :---: | :--- | :--- |
| **`CP-1`: Effect Suspension** | Any call to a suspending effect operation (`Net.*`, `Fs.*`, `Clock.sleep`, `Chan.send`/`recv`, `Lock.acquire`, `ExternAsync` FFI adapter) | Zone C | Checks latched `PendingCancel` *before* dispatching I/O | Checks `PendingCancel` upon waking from epoll/`io_uring`/timer CQE |
| **`CP-2`: `PersistedCps` Yield** | Any durable yield boundary (`Durable.sleep`, `Durable.await_signal`, `E2` outbox await, `PersistedCps<S>` checkpoint resume) | Zone B | Checks `PendingCancel` *before* persisting `GSP2` frame | Checks `PendingCancel` & `DurableLease.reverify()` on resume (Doc `41` §2.3) |
| **`CP-3`: Concurrency Scope Boundary** | Entry to and join/drain points of `parallel`, `race`, `timeout`, `Conc.pool`, `Durable.fanout_bounded` | Zone B / C | Checks `PendingCancel` *before* spawning child branches (avoids wasted fork) | Propagates `Cancel` downward to all live children before parent drain |
| **`CP-4`: Explicit Cooperative Poll** | Explicit `Conc.checkpoint()` (Zone C) or `Durable.checkpoint()` (Zone B), plus optional compiler-inserted fuel-quantum back-edge poll **only** in unbounded `while` loops that hold `with Conc` or `with Durable` and are **not** inside `!CPS` or masked cleanup | Zone B / C | Evaluates `is_cancelled()` at the explicit call / quantum boundary | Transitions cleanly to `Cancel(tid, r)` without tearing any value |

> **Law `CCP-2` (Zero Hidden Cancellation Inside `!CPS` & `Db.tx`):**  
> Inside any `!CPS` scope (most notably `with Db.tx(...) { ... }`, Doc `41` Law `R3`), all four `CancelPoint` classes are statically forbidden (`E-EFF-CPS-IN-NONCPS`). If an external `Cancel(tid, r)` arrives while a task is executing inside `Db.tx`, the signal is **latched** (`PendingCancel`) and **not** observed mid-transaction. The transaction finishes its bounded SQL work cleanly (or rolls back on `Fail`), and `PendingCancel` is observed at the very next `CancelPoint` after `Db.tx` exits—or triggers the enclosing `compensate` stack if the `Db.tx` was bound with `compensate { ... }` inside a cancelling Saga scope.

> **Law `CCP-3` (Monotonic Cancellation Latch):**  
> Cancellation state per task/branch is a monotonic latch $\theta \in \{\text{None}, \text{PendingCancel}(\text{tid}, r)\}$. Once latched, $\theta$ can **never** be cleared, reset, or swallowed by user code (`catch` cannot intercept `Cancel`, `E-REC-CATCH-HALT`). If multiple cancellation signals arrive before observation (e.g., `.RaceLost` followed by `.Shutdown`), the **first** recorded reason $r_0$ is preserved deterministically as the primary reason while secondary reasons are appended to the structured `Observe` trace metadata (preserving bit-exact `SimRuntime` `CausalHash` parity).

> **Law `CCP-4` (Exact Cancellation Reason Taxonomy):**  
> Every `Cancel(tid, reason)` carries a closed, `Codec`-serializable `CancelReason` sum type from `std.conc`:
> ```gift
> export type CancelReason =
>   | SiblingFailed(branch_idx: U16)
>   | RaceLost(winner_idx: U16)
>   | DeadlineExceeded(deadline_ms: U64)
>   | ParentCancelled
>   | LeaseRevoked
>   | ShutdownGrace
> ```
> User code cannot fabricate arbitrary untyped cancellation tokens; cancellation originates strictly from structured scope transitions, `timeout(d)`, `DurableLease.reverify()` revocation, or `ShutdownCoordinator` `SIGTERM` phases (Doc `51`, Ops Lock §2).

> **Law `CCP-5` (Deterministic Left-to-Right Evaluation Before Any `CancelPoint`):**  
> Per Doc `73` (strict left-to-right call-by-value evaluation), in `f(e1, e2)` where `e1` is pure and `e2` hits a `CancelPoint`, `e1` has already been fully evaluated into a well-typed stack/frame local before `e2` suspends. If `e2` observes `Cancel`, `e1`'s value is in a well-defined initialized state and undergoes deterministic LIFO teardown (`R-Affine-Drop` / `defer`), never leaving uninitialized memory or half-constructed tuples.

---

### 1.3 Small-Step Operational Semantics Extension ($\lambda_{\text{Gift}}$ v2)

Extend the Core $\lambda_{\text{Gift}}$ v2 configuration (`20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`) to a 5-tuple:
$$\langle e,\; \sigma,\; \kappa,\; \mu,\; \theta \rangle$$
where:
- $e$ is the active expression (or terminal outcome $o \in \{\text{Ok}(v), \text{Fail}(err), \text{Cancel}(\text{tid}, r), \text{Halt}(h)\}$),
- $\sigma$ is the store / durable ledger state,
- $\kappa$ is the lexical frame stack (containing evaluation frames, `DeferFrame`, `OnErrFrame`, `CompensateFrame`, `DbTxFrame`, `NurseryFrame`),
- $\mu \in \{\text{Unmasked}, \text{Masked}(b)\}$ is the active cancellation mask with deterministic cleanup budget $b = (\text{deadline}, \text{fuel})$,
- $\theta \in \{\text{None}, \text{PendingCancel}(\text{tid}, r)\}$ is the task-local monotonic cancellation latch.

#### Core Transition Rules

**1. Pure Step Ignores `PendingCancel` (`[E-PURE-NO-CANCEL]`):**
$$\frac{
  \langle e, \sigma \rangle \longrightarrow_{\text{pure}} \langle e', \sigma' \rangle
}{
  \langle e, \sigma, \kappa, \mu, \theta \rangle \longrightarrow \langle e', \sigma', \kappa, \mu, \theta \rangle
} \quad \text{[E-PURE-NO-CANCEL]}$$
*(Applies identically whether $\theta = \text{None}$ or $\theta = \text{PendingCancel}(\text{tid}, r)$ — pure steps NEVER observe cancellation.)*

**2. Unmasked `CancelPoint` Observes `PendingCancel` (`[E-CANCEL-AT-YIELD]`):**
$$\frac{
  e = \mathcal{E}[\text{cp}] \quad \text{cp} \in \{\text{CP-1}, \text{CP-2}, \text{CP-3}, \text{CP-4}\} \quad
  \mu = \text{Unmasked} \quad \theta = \text{PendingCancel}(\text{tid}, r)
}{
  \langle e, \sigma, \kappa, \text{Unmasked}, \text{PendingCancel}(\text{tid}, r) \rangle
  \longrightarrow
  \langle \text{Cancel}(\text{tid}, r), \sigma, \kappa, \text{Unmasked}, \text{PendingCancel}(\text{tid}, r) \rangle
} \quad \text{[E-CANCEL-AT-YIELD]}$$

**3. Masked `CancelPoint` Defers `PendingCancel` While Budget Remains (`[E-CANCEL-MASKED-DEFER]`):**
$$\frac{
  \text{cp} \in \text{AllowedCleanupCP} \quad \mu = \text{Masked}(b) \quad b.\text{remaining} > 0
}{
  \langle \text{cp}, \sigma, \kappa, \text{Masked}(b), \theta \rangle
  \longrightarrow
  \langle \text{exec}(\text{cp}), \sigma', \kappa, \text{Masked}(b'), \theta \rangle
} \quad \text{[E-CANCEL-MASKED-DEFER]}$$
*(Where $b'$ decrements fuel and advances monotonic/virtual clock; $\theta$ stays latched and is NOT lost.)*

**4. Cleanup Mask Budget Exhaustion Escalates to `Halt` (`[E-CANCEL-MASK-EXHAUSTED]`):**
$$\frac{
  \mu = \text{Masked}(b) \quad (b.\text{fuel} = 0 \;\lor\; \text{clock\_now} \ge b.\text{deadline})
}{
  \langle e, \sigma, \kappa, \text{Masked}(b), \theta \rangle
  \longrightarrow
  \langle \text{Halt}(\text{CleanupBudgetExhausted}), \sigma, \kappa, \text{Unmasked}, \theta \rangle
} \quad \text{[E-CANCEL-MASK-EXHAUSTED]}$$

---

### 1.4 Why This Eliminates Rust's `select!` Partial-Future-Drop Corruption & `async Drop` Dilemma

| Failure Mode in Rust Async (`tokio`) | Root Cause in Rust | How Gift v1.0 Class A25 Eliminates It Structurally |
| :--- | :--- | :--- |
| **Partial-Future-Drop Data Corruption** (e.g., `AsyncBufRead::read_line` or framed codec dropped mid-frame inside `tokio::select!`) | `select!` silently drops losing futures at any `.await` without letting them finish or roll back their buffer cursor; no compiler check distinguishes cancel-safe vs. non-cancel-safe futures. | 1. **Cooperative `CancelPoint`s + Static `CancelSafe` Check (`E-CONC-NON-CANCEL-SAFE`):** Any linear/stateful protocol handle that cannot be cleanly cancelled at a `CancelPoint` is rejected statically inside `race` arms (see §3.4).<br>2. **Stateful readers** (`FramedReader<T>`) either keep their cursor invariant across `CancelPoint`s (marked `CancelSafe`) or require explicit `defer`/`compensate` teardown. |
| **The `async Drop` Dilemma** (needing to flush a socket, release a distributed lock, or refund a payment on cancellation) | Rust's `Drop::drop(&mut self)` is synchronous and cannot `.await`; attempting to spawn a detached cleanup task inside `Drop` breaks structured concurrency and loses backpressure. | Gift separates teardown into **two clean, orthogonal tiers**:<br>1. **Tier 1 — O(1) Synchronous `R-Affine-Drop`:** Zero-I/O affine teardown (`Chan::drop` enqueuing `RESET_STREAM`, `AsyncDmaLease` CQE reclaim, `Secret<T>` zeroing, `ScopeLease` permit return).<br>2. **Tier 2 — Lexical Masked Cleanup (`defer` / `on_err` / `compensate`):** First-class effectful cleanup frames executed in strict LIFO order under a bounded cancellation mask **before** the scope exits. Zero `async Drop` trait needed! |
| **Orphaned In-Flight HTTP / DB Work After `select!` Returns** | Dropping a future only stops polling it locally; an already-transmitted HTTP request or spawned blocking task keeps running as a zombie. | **Mandatory Structured Tree Join (§3.1) & `DrainingLosers` (Doc `70`):** `race` NEVER returns the winner's value until every losing branch has drained its masked cleanup and reconciled any `DISPATCHING` outbox row. |

---

## 2. Pillar 2: Cleanup (`defer` / `on_err` / `compensate`) Under the 4-Way Outcome Lattice (`Ok | Fail | Cancel | Halt`)

### 2.1 Zero-Keyword Surface Syntax & Semantic Separation of the 4 Cleanup / Recovery Constructs

Preserving Supreme Audit Constitution Laws 4–6 (`+0` global keywords, `+0` contextual keywords, `+0` `@` attributes, `+0` EBNF productions), Gift v1.0 provides **four cleanly separated, non-overlapping constructs**:

| Construct | Surface Syntax (M40 EBNF — Zero Grammar Change) | Scope & Zone | Primary Purpose | Can Swallow Outcome? |
| :--- | :--- | :--- | :--- | :---: |
| **`catch`** | `expr catch { Pat => recovery }` (M40 `CatchExpr`) | Zone A / B / C | Recover domain `Fail(e)` into `Ok(v)` | **Yes** (`Fail -> Ok`); **never** `Cancel`/`Halt` (`E-REC-CATCH-HALT`) |
| **`defer`** | `Scope.defer(() => cleanup)` (re-exported as `defer(() => ...)` in `std.scope`) | Zone A / B / C (lexical block) | Unconditional local resource teardown (close file, release lock, emit metric, revoke lease) | **No** (infallible `! Never`; preserves triggering `Ok`/`Fail`/`Cancel`) |
| **`on_err`** | `Scope.on_err(e => hook)` (re-exported as `on_err(e => ...)` in `std.scope`) | Zone A / B / C (lexical block) | Error-only diagnostic / rollback hook observing `Fail(e)` without swallowing it | **No** (infallible `! Never`; re-propagates original `Fail(e)`) |
| **`compensate`** | `let x = expr compensate { undo }` (M40 `LetStmt`) | Zone B (`Durable` / `PersistedCps` outside `Db.tx`) | Durable Saga compensating transaction persisted in `GSP2` Branch Ledger | **No** (unwinds committed work on `Fail`/`Cancel`; escalates retry exhaustion to `Halt`) |

> **Syntactic Alignment Note (`+0` Keywords):** `defer` and `on_err` are ordinary `LowerIdent` library functions in `std.scope` recognized as compiler intrinsics at `P1.0`/`P2.5` (lowering directly to `CirFrame::Defer` and `CirFrame::OnErr` trampolines, Doc `46` & Lowering Lock §4). `compensate` is already a frozen contextual keyword in M40 `LetStmt`. Zero global or contextual keywords are added.

---

### 2.2 The Normative 4-Way Outcome Execution Matrix (`CLN-1`)

Gift's 4-Way Outcome Lattice (`20_` §2.3, `41_` §3.1) is strictly totally ordered:
$$\text{Ok}(v : T) \;\sqsubseteq_{\mathcal{O}}\; \text{Fail}(e : \text{nf}(E)) \;\sqsubseteq_{\mathcal{O}}\; \text{Cancel}(\text{tid}, r) \;\sqsubseteq_{\mathcal{O}}\; \text{Halt}(h)$$

When execution exits a lexical block $B$ with outcome $O$, **every** registered handler and resource frame in $B$ obeys the following **irreversible execution matrix**:

| Cleanup / Recovery Mechanism | On `Ok(v)` | On `Fail(e)` | On `Cancel(tid, r)` | On `Halt(h)` (Unrecoverable) | Cancellation Mask During Execution |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **`defer(() => ...)`** | **RUNS** (LIFO) | **RUNS** (LIFO) | **RUNS** (LIFO) | **SKIPPED** (never runs on unrecoverable `Halt`) | **Masked** (`Masked(b_cleanup)`) |
| **`on_err(e => ...)`** | **SKIPPED** | **RUNS** (LIFO, receives `e`) | **SKIPPED** | **SKIPPED** | **Masked** (`Masked(b_cleanup)`) |
| **`let x = e compensate { ... }`** *(Saga / `PersistedCps`)* | **SKIPPED** *(promoted to parent Saga stack)* | **RUNS** (LIFO, durable) | **RUNS** (LIFO, durable) | **FROZEN** *(Law R7/R8: preserved in `GSP2` ledger for operator audit/reconciliation)* | **Masked** (`Masked(b_comp)` — Law R6 detaches expired forward `timeout`) |
| **`catch { ... }`** | **SKIPPED** | **INTERCEPTS** (`Fail -> Ok` or narrowed `Fail`) | **BYPASSED** (`E-REC-CATCH-HALT`) | **BYPASSED** (`E-REC-CATCH-HALT`) | N/A (normal unmasked execution) |
| **O(1) `R-Affine-Drop`** (`ScopeLease`, `Bulkhead` permit, `Chan<S>` `RESET_STREAM`, `AsyncDmaLease<T>`, `Secret<T>` zeroize) | **RUNS** (LIFO, O(1)) | **RUNS** (LIFO, O(1)) | **RUNS** (LIFO, O(1)) | **RUNS** (LIFO, O(1) — Law R7 prevents process-wide permit/memory/secret leaks) | Uninterruptible O(1) synchronous (zero I/O, zero `CancelPoint`) |

> **Why `defer` Does NOT Run on `Halt(h)` (`CLN-2`):**  
> `Halt(h)` represents an unrecoverable invariant/isolation/safety breach (`TenantIsolationViolation`, `AMBIGUOUS_HALT`, `CompensationExhausted`, `CleanupBudgetExhausted`, `FfiPanicContainment`). Executing arbitrary user `defer` logic after an unrecoverable invariant violation risks corrupting external state or cascading secondary failures. Instead, only O(1) runtime-trusted `R-Affine-Drop` frames (`ScopeLease`, `Bulkhead`, `Chan` `RESET_STREAM`, `Secret<T>` byte-zeroing) execute deterministically to protect host health, while `compensate` stacks are durably frozen in `GSP2` (`scope_state = 'Halted'`) and `GFAUDIT1` alerts operators.

---

### 2.3 Strict Unified LIFO Ordering & Secondary-Outcome Composition (`CLN-3`, `CLN-4`)

#### Law `CLN-3` (Unified Reverse-Registration LIFO Stack)
Within any lexical block $B$, `defer`, `on_err`, `compensate`, and local `R-Affine-Drop` bindings push frames onto a single **lexical unwind stack** $\mathcal{C}_B$ in exact left-to-right statement order (Doc `73`). Upon exiting $B$ with outcome $O$, $\mathcal{C}_B$ pops strictly from top to bottom (reverse registration order), executing each frame iff the §2.2 matrix enables it for $O$.

**Concrete Interleaving Trace:**
```gift
use std.scope.{defer, on_err}

fn process_shipment(req: ShipReq) -> TrackingId ! ShipErr with Durable + Db + Carrier + Lock + Observe {
  let guard = Lock.acquire(req.order_id)?
  defer(() => Lock.release(guard))                       // Frame 1 (defer)

  on_err(e => Observe.counter("ship.failed", e.code()))  // Frame 2 (on_err)

  let label = Carrier.create_label(req)?
    compensate { Carrier.void_label(label) }             // Frame 3 (compensate)

  let tmp = Fs.create_temp("manifest")?
  defer(() => Fs.remove_best_effort(tmp))                // Frame 4 (defer)

  Carrier.dispatch(label, tmp)?                          // <-- Exit Point X
  label.tracking_id
}
```

| Outcome at Exit Point `X` | Exact Execution Order (Strict LIFO) | Final Returned Outcome |
| :--- | :--- | :--- |
| **`Ok(tracking_id)`** | Frame 4 (`Fs.remove_best_effort`) $\to$ *(Frame 3 promoted to caller Saga stack)* $\to$ *(Frame 2 skipped)* $\to$ Frame 1 (`Lock.release`) | `Ok(label.tracking_id)` |
| **`Fail(CarrierErr.Down)`** | Frame 4 (`Fs.remove_best_effort`) $\to$ Frame 3 (`Carrier.void_label`, durable) $\to$ Frame 2 (`Observe.counter`) $\to$ Frame 1 (`Lock.release`) | `Fail(CarrierErr.Down)` |
| **`Cancel(tid, .DeadlineExceeded)`** | Frame 4 (`Fs.remove_best_effort`) $\to$ Frame 3 (`Carrier.void_label`, durable) $\to$ *(Frame 2 `on_err` SKIPPED!)* $\to$ Frame 1 (`Lock.release`) | `Cancel(tid, .DeadlineExceeded)` |
| **`Halt(TenantIsolationViolation)`** | *(Frames 4, 2, 1 user `defer`/`on_err` SKIPPED; Frame 3 `compensate` FROZEN in `GSP2`)*; only O(1) `R-Affine-Drop` runtime leases unwind | `Halt(TenantIsolationViolation)` |

> **Critical Design Check on `on_err` vs `Cancel`:** Notice why `on_err` does **not** run on `Cancel`: losing a `race` (`Cancel(.RaceLost)`) or graceful shutdown (`Cancel(.ShutdownGrace)`) is **not** a domain error! Firing error metrics or failure alerts (`on_err`) on healthy `race` losers would cause false-positive incident pages. Cleanup that must run on *both* `Fail` and `Cancel` belongs in `defer` (for local resources) or `compensate` (for durable Saga reversals).

#### Law `CLN-4` (Static Infallibility of `defer`/`on_err` & Secondary-Outcome Composition)
1. **`defer` and `on_err` MUST be statically infallible (`! Never`):**
   - If a `defer(() => e)` or `on_err(err => e)` body has a non-`Never` error row `! E`, the compiler rejects it at `P2.0` with **`E-CONC-DEFER-FALLIBLE`** / **`E-CONC-ONERR-FALLIBLE`** (quick-fix: handle the error locally with `catch` or log via `Observe`).
   - *Rationale:* Eliminates C++'s `std::terminate` on double-exception and Python/Java's silent exception masking where a teardown error overwrites the primary business error.
2. **If `defer`/`on_err` triggers `Halt(h)`** (e.g., `CleanupBudgetExhausted` or `FfiPanicContainment`):
   - By lattice dominance ($\text{Ok} \sqsubseteq \text{Fail} \sqsubseteq \text{Cancel} \sqsubseteq \text{Halt}$), `Halt(h)` immediately supersedes the prior outcome, skips remaining user `defer`/`on_err` frames, freezes remaining `compensate` frames, runs O(1) `R-Affine-Drop`, and propagates `Halt(h)`.
3. **`compensate` may be fallible (`! E_comp`)** subject to Law `R2` (Doc `41` §3.2):
   - Retried deterministically up to `[limits.saga].max_compensate_retries` using the domain-separated idempotency key `k_comp = BLAKE3("GIFT:CPS:COMP:KEY:V1\0" || ...)` (Doc `70` §2.1).
   - If retries exhaust or `[limits.saga].compensate_timeout_ms` expires, `Abort(Cont)` escalates to `Halt(CompensationExhausted)` (never silently drops a failed refund or lock release).
4. **No Non-Local Control Flow Escape from Cleanup:**
   - `return`, `break`, `continue`, or `fail` targeting an enclosing scope outside a `defer`, `on_err`, or `compensate` body is statically rejected at `P1.0`/`P2.0` (`E-CONC-CLEANUP-ESCAPE`).

---

### 2.4 Masked Cancellation During Cleanup (`MASK-1..MASK-5`)

Unmasked cleanup is a fatal concurrency bug: if a parent `timeout(5s)` or `SIGTERM` arrives 1ms after a task begins `defer(() => Lock.release(guard))` or `compensate { Payment.refund(c) }`, cancelling the cleanup mid-flight leaks the lock or abandons the refund. Conversely, *unbounded* uninterruptible cleanup can hang a process forever. Gift v1.0 locks **Bounded Masked Cleanup**:

1. **Law `MASK-1` (Automatic Mask Entry):**  
   Entering any `defer`, `on_err`, or `compensate` frame automatically transitions $\mu : \text{Unmasked} \to \text{Masked}(b)$ and restores the prior $\mu$ upon frame exit. User code never manually toggles raw interrupt masks (preventing forgotten unmask bugs).
2. **Law `MASK-2` (Forward Deadline Detachment — Aligned with Law `R6`):**  
   If the task was cancelled by an expired forward `timeout(d)` (`Cancel(.DeadlineExceeded)`), entering cleanup **detaches** the expired forward deadline and installs a fresh deterministic cleanup budget $b$:
   - For Zone C `defer` / `on_err`:
     - Wall/virtual deadline: `[limits.conc].cleanup_timeout_ms` (default: `5_000` ms, configurable in `gift.toml`)
     - Execution fuel: `[limits.conc].cleanup_fuel_budget` (default: `10_000_000` fuel units)
   - For Zone B `compensate`:
     - Wall/virtual deadline: `[limits.saga].compensate_timeout_ms` (default: `30_000` ms)
     - Max retries: `[limits.saga].max_compensate_retries` (default: `8`)
3. **Law `MASK-3` (Strict Monotonic Budget Narrowing on Nested Cleanup):**  
   If a `defer` or `compensate` body itself registers an inner `defer` or invokes a helper containing `defer`, the inner frame inherits:
   $$b_{\text{inner}} = \min(b_{\text{outer\_remaining}},\; b_{\text{frame\_default}})$$
   Cleanup budgets can **never** expand via nesting or recursion, guaranteeing strict upper-bounded termination of any cleanup tree.
4. **Law `MASK-4` (Static Prohibition of Unbounded Concurrency & CPS Yields in `defer`/`on_err`):**  
   - Inside `defer` and `on_err`: `PersistedCps` yields (`Durable.*`), `parallel`, `race`, `Conc.pool`, and unbounded `while` loops are statically rejected (**`E-CONC-CLEANUP-UNBOUNDED`**). Only O(1) local operations and bounded synchronous/short-I/O teardown (e.g., `Lock.release`, `Fs.remove`, `Observe.*`, bounded socket close) are permitted.
   - Inside `compensate`: Bounded idempotent/reconcilable `Durable` / `Db.tx` / `E2` operations are permitted (Law `R2`), while `E-REC-COMPENSATE-NON-IDEMPOTENT` rejects `OpaqueNonIdem` calls.
5. **Law `MASK-5` (Deterministic Budget-Expiry Escalation & `SIGTERM` Coordination):**  
   - If a masked `defer`/`on_err` exceeds `cleanup_timeout_ms` or `cleanup_fuel_budget`, the runtime aborts the hung cleanup frame at its next `CancelPoint`/fuel tick, logs a structured `GFAUDIT1` event (`CleanupBudgetExceeded { fn_sym, elapsed_ms, fuel_used }`), and escalates to **`Halt(CleanupBudgetExhausted)`**.
   - During `ShutdownCoordinator` Phase 2/3 (`SIGTERM`, Ops Lock §2), `cleanup_timeout_ms` is additionally capped by the remaining `GIFT_SHUTDOWN_GRACE_MS` phase budget so a single wedged `defer` can never violate Kubernetes `terminationGracePeriodSeconds`.

---

## 3. Pillar 3: `parallel` / `race` / `timeout` Exact Cancellation Propagation & Structured Tree Join

### 3.1 The Structured Tree Join Invariant (`TREE-JOIN-1..TREE-JOIN-4`)

Every structured concurrency construct in Gift v1.0 (`parallel { ... }`, `parallel(max_inflight: N) for x in xs { ... }`, `race { ... }`, `Conc.pool`, `Durable.fanout_bounded`) compiles to a lexical **`NurseryScope`** (Zone C, Doc `51`) or **`GSP2` Scope Ledger** (Zone B, Doc `70`) obeying four unbreakable structural invariants:

1. **Law `TREE-JOIN-1` (Zero Orphan Tasks / Zero Detached Spawn):**  
   Gift v1.0 provides **zero** unstructured fire-and-forget spawn primitives (`go`, `tokio::spawn`, `thread::spawn`) in `std.conc` or `std.durable`. Every concurrent branch is strictly owned by a lexical parent scope $\mathcal{S}$.
2. **Law `TREE-JOIN-2` (Mandatory Recursive Drain Before Scope Exit):**  
   A parent scope $\mathcal{S}$ **MUST NOT** return `Ok(v)`, propagate `Fail(e)` / `Cancel(tid, r)` / `Halt(h)`, or execute any statement lexically following $\mathcal{S}$ until **every** child branch $b_i \in \mathcal{S}$ (and, inductively, every nested grandchild scope inside $b_i$) has reached a terminal state:
   - Zone C: $\forall i,\; \text{state}(b_i) \in \{\texttt{Completed}, \texttt{Quiesced}, \texttt{Halted}\}$ (after all masked `defer` + `R-Affine-Drop` frames finish).
   - Zone B (`PersistedCps`): $\forall i,\; \text{state}(b_i) \in \{\texttt{Committed}, \texttt{Cancelled}, \texttt{Compensated}, \texttt{Halted}\}$ (after all `PENDING` outbox rows are `CANCELLED`, all `DISPATCHING` outbox rows are reconciled, and all committed `compensate` frames unwind LIFO).
3. **Law `TREE-JOIN-3` (Zero Background Zombie Writes):**  
   Because of `TREE-JOIN-2` + Disjoint Linear Separation ($\Gamma_1 \bowtie \Gamma_2$, `E-MEM-LINEAR-SPLIT`), once a `parallel`, `race`, or `timeout` expression exits, **zero** background tasks from that scope remain alive, **zero** borrowed/owned references outlive the scope, and **zero** zombie DB/HTTP writes can race with the parent's continuation.
4. **Law `TREE-JOIN-4` (Deterministic Fixed-Lexical Poll & Tie-Break Order):**  
   Zero `tokio::select!` random-branch non-determinism in production or DST:
   - Branches are indexed strictly in lexical source order `0, 1, ..., k-1` (with `timeout(d)` at index `k`).
   - `SimRuntime` `EventPQ` orders concurrent events strictly by `(virtual_time, priority, node_id, seq_no)` with locked priority order:
     $$\texttt{P\_CANCEL}(0) < \texttt{P\_COMPLETION}(1) < \texttt{P\_TIMER}(2) < \texttt{P\_SPAWN}(3) < \texttt{P\_POOL\_WAKE}(4)$$
   - **Exact-Deadline Fairness Rule `TF-1`:** If a work branch completes at the exact same logical tick `t == deadline_at` as `timeout(d)`, `P_COMPLETION(1) < P_TIMER(2)` guarantees the completed work branch **deterministically beats** `timeout(d)`.

---

### 3.2 Exact Cancellation Propagation Matrix for `parallel`, `race`, and `timeout`

#### A. `parallel { b_0, b_1, ..., b_{k-1} }` and `parallel(max_inflight: N) for x in xs { body }`

| Trigger Event | Exact Propagation & Drain Protocol | Outcome Returned by `parallel` |
| :--- | :--- | :--- |
| **All branches `Ok(v_i)`** | All $k$ branches join; branch compensation stacks merge in fixed lexical order ($\Sigma_{\text{parent}} \mathbin{++} \Sigma_0 \mathbin{++} \dots \mathbin{++} \Sigma_{k-1}$). | `Ok((v_0, ..., v_{k-1}))` (or `Ok(Vec<T>)` in index order for `parallel for`) |
| **First branch $i$ returns `Fail(e)`** *(Tie-break: lowest `branch_idx` at same tick)* | 1. Parent latches primary `Fail(e)` and broadcasts `Cancel(tid, .SiblingFailed(i))` to all still-running branches $j \neq i$ (and halts launching unstarted `parallel for` iterations).<br>2. All running branches observe `Cancel` at their next `CancelPoint` and run masked `defer` + LIFO `compensate`.<br>3. Any branch $m \neq i$ that had *already* returned `Ok` has its committed `compensate` stack unwound in strict reverse lexical order (`k-1` down to `0`).<br>4. Parent exits **only after** all $k$ branches reach terminal state. | `Fail(e)` (or `Halt(h)` if any branch halts during drain, by $\sqsubseteq_{\mathcal{O}}$) |
| **External `Cancel(tid, r)` arrives at parent** | Parent immediately broadcasts `Cancel(tid, r)` to all active children, drains all children's masked `defer` + LIFO `compensate` (plus reverse-lexical unwind of already-`Ok` siblings), then exits. | `Cancel(tid, r)` (or `Halt(h)` if any branch halts during drain) |
| **Any branch returns `Halt(h)`** | Parent immediately broadcasts `HaltPropagation` to all children: user `defer`/`on_err` are skipped, all `compensate` stacks are **frozen** (Law `R7`), O(1) `R-Affine-Drop` leases release, and parent exits. | `Halt(h)` |

#### B. `race { let p_0 = e_0 => k_0, ..., let p_{k-1} = e_{k-1} => k_{k-1}, [timeout(d) => k_t] }`

Notice the **two-phase evaluation structure** encoded directly in M40 `RaceArm` (`81_` L431–433):
- **Phase 1 (Concurrent Race):** All `e_0, ..., e_{k-1}` (and optional virtual timer branch `k` for `timeout(d)`) execute concurrently inside the scope.
- **Phase 2 (Post-Drain Winner Continuation):** Once winner $w$ is locked and **all** losing branches $j \neq w$ have completely finished their masked drain (`Quiesced` / `{Cancelled, Compensated}`), **only then** does the winning arm's continuation `k_w` execute in the parent scope!

| Trigger Event | Exact Propagation & Drain Protocol | Outcome Returned by `race` |
| :--- | :--- | :--- |
| **Branch $w$ first settles `Ok(v_w)`** | 1. Scope atomically locks `winner = w` (Postgres single-writer CAS in `PersistedCps`, Doc `70` §3.2; fixed lexical tie-break in Zone C).<br>2. Scope enters **`DrainingLosers`**, broadcasting `Cancel(tid, .RaceLost(w))` to all $j \neq w$.<br>3. All losers run masked `defer` + LIFO `compensate` (and reconcile any `DISPATCHING` outbox rows).<br>4. **After** 100% of losers are terminal, promote winner's $\Sigma_w$ to parent and execute continuation `k_w` with `p_w = v_w`. | Outcome of `k_w` |
| **Branch $w$ first settles `Fail(e)`** | Same first-to-settle contract (Doc `51` §1.5): locks `winner = w`, cancels & drains all siblings $j \neq w$ with `Cancel(tid, .RaceLost(w))` (unwinding any committed loser work), and returns `Fail(e)` (does **not** run `k_w`). *(For "ignore individual failures until all fail", use `std.conc.race_ok` / `Hedge.after`, which explicitly waits for the first `Ok` and collects `Fail`s only if all branches fail.)* | `Fail(e)` (or `Halt(h)` if drain halts) |
| **`timeout(d)` fires at `deadline_at`** *(and no work branch settled at `t <= deadline_at`, Rule `TF-1`)* | 1. Scope atomically locks `winner = k` (timer branch).<br>2. Broadcasts `Cancel(tid, .DeadlineExceeded(d))` to all work branches `0..k-1`.<br>3. Drains 100% of work branches (masked `defer` + LIFO `compensate` + `DISPATCHING` reconciliation).<br>4. **After** 100% of work branches are terminal, executes `k_t` (e.g., `fail .TimedOut` or fallback value). | Outcome of `k_t` |
| **External `Cancel(tid, r)` arrives at parent** | Broadcasts `Cancel(tid, r)` to all branches (and cancels timer `k`), drains all branches completely, skips all `k_i`, propagates `Cancel(tid, r)`. | `Cancel(tid, r)` |
| **Any branch returns `Halt(h)`** | Immediately freezes all `compensate` stacks (Law `R7`), releases O(1) `R-Affine-Drop` leases across siblings, skips all `k_i`, propagates `Halt(h)`. | `Halt(h)` |

---

### 3.3 The Timeout Contract (`TO-1..TO-4`)

1. **Law `TO-1` (Monotonic Clock in Zone C; Persisted Absolute Deadline in Zone B):**
   - In Zone C (`Conc`), `timeout(d)` computes `deadline = Clock.mono_now() + d` **once** upon scope entry (immune to NTP wall-clock jumps).
   - In Zone B (`Durable` / `PersistedCps`), `timeout(d)` persists `deadline_at = scope_created_at + d` into `gift_cps_scopes.deadline_at` **once** upon scope creation (Doc `70` §1.2 Case 2C). A pod crash and restart 10 seconds later **never** resets or extends the deadline.
2. **Law `TO-2` (Nested Timeouts Compose by Minimum):**
   - If an outer scope has remaining deadline $D_{\text{outer}}$ and an inner scope specifies `timeout(d_inner)` with $D_{\text{inner}} = \text{now} + d_{\text{inner}}$, the effective deadline is $\min(D_{\text{outer}}, D_{\text{inner}})$. If $D_{\text{outer}}$ expires first, the outer scope cancels the inner scope via `Cancel(tid, .DeadlineExceeded(D_outer))`, bypassing the inner `timeout`'s `k_t` fallback (because outer cancellation dominates inner timeout handling).
3. **Law `TO-3` (Zero-Duration Timeout `timeout(0ms)`):**
   - `timeout(0ms)` is legal and deterministic: because `P_COMPLETION(1) < P_TIMER(2)` (`TF-1`), any work branch that is already synchronously ready at tick `t_0` wins; otherwise the timer fires immediately at `t_0` and drains all suspending branches.
4. **Law `TO-4` (Timeout Expiration Never Cuts Off Cleanup):**
   - A `timeout(d)` budget governs **forward execution only**. Once `timeout(d)` triggers `Cancel(.DeadlineExceeded)`, every cancelled branch's `defer` and `compensate` frames execute under their fresh masked cleanup budget (`MASK-2` / Law `R6`).

---

### 3.4 Static Verification of Cancellation Safety: `CancelSafe` & `E-CONC-NON-CANCEL-SAFE`

#### Why `race` Requires Stronger Static Resource Verification Than `parallel`
In `parallel { a, b }`, cancellation is an abnormal abort path (`SiblingFailed` or external `Cancel`). In `race { a, b }`, **normal `Ok` completion of ANY branch GUARANTEES that every losing branch will be cancelled at whichever `CancelPoint` it is currently suspended on.**

If a `race` arm holds a **linear or one-shot resource** live across a `CancelPoint` without a compiler-verified cancellation discharge path, cancelling the losing arm would either:
- **Leak the linear resource** (violating exact-once consumption of `OneShotLease<Cap>`, `MustConsume<T>`, or `StaleView<D<S>>`), OR
- **Corrupt protocol / external state** (e.g., an `OpaqueNonIdem` external write with no compensation, or a non-cancel-safe stateful buffer cursor).

#### The Trait-Free Structural `CancelSafe` Classification (`P2.5` `gift-memir`)

Consistent with Gift's trait-free design (Law 5), `CancelSafe` is a **compiler-derived structural property** (checked at `P2.5` in `gift-memir` via liveness analysis across `CancelPoint`s), with zero user-facing trait boilerplate:

| Resource / Type Category | `CancelSafe` Status | Exact Rule & Mechanism |
| :--- | :---: | :--- |
| **Pure value types** (`Int`, `Text`, `Vec<T>`, `Map<K, V>`, records/sums of `CancelSafe` fields, `CowArc<T>`) | **`CancelSafe`** | Automatically dropped cleanly with zero side effects at any `CancelPoint`. |
| **O(1) `R-Affine-Drop` handles** (`Chan<S>`, `AsyncDmaLease<T>`, `ScopeLease`, `Secret<T>`, `BulkheadPermit`) | **`CancelSafe`** | Built-in O(1) synchronous teardown (`RESET_STREAM`, CQE reclaim, byte-zeroing, permit release) is guaranteed safe at every `CancelPoint`. |
| **Linear / One-Shot tokens WITH lexical discharge** (`OneShotLease<Cap>` paired with `defer(() => cap.revoke())`, or `Durable` step paired with `compensate { ... }` where $\iota \sqsubseteq_{\mathcal{I}} \text{Reconcilable}$) | **`CancelSafe` (Discharged)** | `gift-memir` verifies that the `Cancel` CFG edge from every `CancelPoint` where the token is live flows through a masked `defer`/`compensate` frame that linearly consumes/revokes the token (`RevokedLease<Cap>`). |
| **Linear / One-Shot tokens WITHOUT lexical discharge** (`OneShotLease<Cap>`, `MustConsume<T>`, un-reentered `StaleView<D<S>>` moved into a `race` arm without discharge) | **`!CancelSafe`** | **Hard compile error `E-CONC-NON-CANCEL-SAFE`** if live across any `CancelPoint` inside a `race` arm! |
| **Zone A / Synchronous Pins** (`SyncPinLease<T>`, `Db.Tx` witness) | **`!CancelSafe` & `!CPS`** | Rejected even earlier by `E-MEM-PIN-CONC` / `E-EFF-TX-CONC`. |
| **`OpaqueNonIdem` `E2` effects without `compensate`** inside `Durable` `race` | **`!CancelSafe`** | Rejected statically by **`E-CONC-NON-CANCEL-SAFE`** (a losing branch cannot safely be abandoned or auto-compensated after hitting an opaque non-idempotent external endpoint). |
| **Stateful non-cancel-safe protocol cursors** (e.g., `UnframedStreamWriter` mid-chunk without `defer` abort) | **`!CancelSafe`** | Marked `!CancelSafe` in `std.net` / `std.fs` signature; rejected by **`E-CONC-NON-CANCEL-SAFE`** if live across a `CancelPoint` inside `race`. |

#### Formal Typing & Liveness Rule (`[T-RACE-CANCEL-SAFE]`)

For every arm $i \in \{0, \dots, k-1\}$ of `race { let p_0 = e_0 => k_0, ... }`:
Let $\text{LiveAtCP}(e_i, \text{cp})$ be the set of owned/linear bindings $(x : \tau)$ live across `CancelPoint` $\text{cp} \in e_i$ (computed by backward liveness analysis on `CirBody` at `P2.5`). Let $\text{DischargedOnCancel}(e_i, \text{cp})$ be the set of bindings linearly consumed along the `Cancel` unwind path from $\text{cp}$ via registered `defer` or `compensate` frames.

$$\frac{
  \forall i \in \{0..k-1\},\; \forall \text{cp} \in \text{CancelPoints}(e_i),\;
  \forall (x : \tau) \in \text{LiveAtCP}(e_i, \text{cp}) \setminus \text{DischargedOnCancel}(e_i, \text{cp}),\;
  \text{CancelSafe}(\tau)
}{
  \Gamma \vdash \texttt{race } \{ \dots \} \;\text{cancel-safe}
} \quad \text{[T-RACE-CANCEL-SAFE]}$$

If any $(x : \tau)$ fails this check, `P2.5` emits **`E-CONC-NON-CANCEL-SAFE`** with exact spans for: (1) where `x` was acquired/captured, (2) the `CancelPoint` inside the `race` arm where `x` is live, and (3) a `MachineApplicable` fix hint:
- **Fix 1:** Register a masked discharge hook (`defer(() => revoke(x))` or `compensate { ... }`) immediately upon acquisition.
- **Fix 2:** Move acquisition/consumption of `x` out of the raced expression `e_i` into the **post-drain winning continuation** `=> k_i` (which only runs after the arm wins and all losers have drained!).

**Concrete Compile-Time Catch vs. Clean Fix:**
```gift
// REJECTED AT P2.5: E-CONC-NON-CANCEL-SAFE
// `lease: OneShotLease<PaymentAuth>` is moved into arm 0 and held live across
// `GatewayA.authorize` (CancelPoint CP-1) without a cancel-discharge hook!
fn bad_race(lease: OneShotLease<PaymentAuth>) -> AuthId ! PayErr with Conc + GatewayA + GatewayB + Clock {
  race {
    let id = GatewayA.authorize(lease)? => id,           // ERROR: E-CONC-NON-CANCEL-SAFE
    timeout(2s) => fail .TimedOut,
  }
}

// ACCEPTED AT P2.5 (Pattern A: Explicit Masked Discharge via defer/compensate)
fn good_race_discharged(req: PayReq) -> AuthId ! PayErr with Durable + GatewayA + GatewayB + Clock {
  race {
    let auth = GatewayA.reserve(req)?
      compensate { GatewayA.void_reserve(auth) }         // Discharged on Cancel(.RaceLost / .DeadlineExceeded)
    => auth.id,
    let auth = GatewayB.reserve(req)?
      compensate { GatewayB.void_reserve(auth) }
    => auth.id,
    timeout(2s) => fail .TimedOut,
  }
}

// ACCEPTED AT P2.5 (Pattern B: Acquire/Consume OneShotLease in Post-Drain Continuation `=>`)
fn good_race_post_drain(lease: OneShotLease<PaymentAuth>, req: PayReq)
  -> AuthId ! PayErr with Conc + GatewayA + GatewayB + Clock
{
  race {
    let quote_a = GatewayA.quote(req)? => GatewayA.commit(lease, quote_a)?, // `lease` NOT captured in raced expr!
    let quote_b = GatewayB.quote(req)? => GatewayB.commit(lease, quote_b)?, // Consumed ONLY by the single winner!
    timeout(2s) => {
      lease.revoke()                                     // Discharged on timeout too!
      fail .TimedOut
    },
  }
}
```
> **Note on Pattern B:** Because only **one** `race` arm's post-drain continuation `=> k_w` ever executes (strictly after `DrainingLosers` completes), `gift-memir` allows a single outer `OneShotLease<Cap>` to be linearly consumed in **each** arm's mutually-exclusive post-drain `=> k_i` continuation (just like mutually-exclusive `match` arms!), while still forbidding it from being captured inside the concurrently executing raced expressions `e_i` (`E-MEM-LINEAR-SPLIT` / `E-CONC-NON-CANCEL-SAFE`).

---

## 4. `gift.toml` Configuration Schema (Zero Magic Numbers — Law 9)

All operational cleanup and drain budgets are Class 2 configurable defaults in `gift.toml` (never hardcoded magic numbers in the compiler or runtime):

```toml
[limits.conc]
cleanup_timeout_ms     = 5000        # Masked defer / on_err wall/virtual timeout (ms)
cleanup_fuel_budget    = 10_000_000  # Masked defer / on_err deterministic fuel cap
max_nursery_depth      = 64          # Maximum nested parallel/race scope depth
loop_cancel_quantum    = 4096        # Back-edge cooperative poll quantum in Conc loops

[limits.saga]
compensate_timeout_ms  = 30_000      # Per-frame masked compensate budget (Law R6)
max_compensate_retries = 8           # Retry cap before Halt(CompensationExhausted) (Law R2)
loser_drain_timeout_ms = 60_000      # Max bound for DrainingLosers before Halt escalation
```

---

## 5. Complete Class A25 Diagnostic Catalog (`gift.diag.v1`)

All diagnostics integrate directly into `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` with structured spans and `MachineApplicable` patches where applicable:

| Code | Severity | Pass | Trigger Condition | Actionable Fix / Note |
| :--- | :---: | :---: | :--- | :--- |
| **`E-CONC-NON-CANCEL-SAFE`** | Error | `P2.5` | A `!CancelSafe` linear/one-shot resource (`OneShotLease<Cap>`, `MustConsume<T>`, un-discharged `StaleView`, `OpaqueNonIdem` step, or non-cancel-safe stream) is live across a `CancelPoint` inside a `race` arm without a verified `defer`/`compensate` discharge path. | Add `defer`/`compensate` discharge, or move consumption into the post-drain `=> continuation` arm. |
| **`E-CONC-DEFER-FALLIBLE`** | Error | `P2.0` | A `defer(() => ...)` body has a non-`Never` error row `! E`. | Handle errors locally with `catch` inside `defer` so teardown is infallible (`! Never`). |
| **`E-CONC-ONERR-FALLIBLE`** | Error | `P2.0` | An `on_err(e => ...)` body has a non-`Never` error row `! E`. | Handle errors locally with `catch` inside `on_err` so the primary `Fail(e)` is never masked. |
| **`E-CONC-CLEANUP-UNBOUNDED`** | Error | `P2.5` | `defer` or `on_err` contains a `PersistedCps` yield, `parallel`, `race`, `Conc.pool`, or unbounded `while` loop. | Keep `defer`/`on_err` bounded O(1)/short-teardown; move durable reversal to `compensate { ... }`. |
| **`E-CONC-CLEANUP-ESCAPE`** | Error | `P1.0` | `return`, `break`, `continue`, or `fail` attempts to jump out of a `defer`, `on_err`, or `compensate` body to an enclosing scope. | Remove the non-local control-flow jump from the cleanup block. |
| **`E-CONC-ZERO-BOUND`** | Error | `P6` | `parallel(max_inflight: 0)` statically proven zero (Doc `51` parity). | Supply `max_inflight >= 1`. |
| **`E-REC-CATCH-HALT`** | Error | `P2.0` | Attempting to match `Cancel` or `Halt` inside `catch` (Doc `41` parity). | Remove `Cancel`/`Halt` arm; use `defer` or `compensate` for cancellation teardown. |
| **`E-MEM-LINEAR-SPLIT`** | Error | `P2.5` | Sibling branches of `parallel` or `race` both capture the same linear token or `&mut` place ($\Gamma_1 \not\bowtie \Gamma_2$). | Split ownership disjointly or move consumption into mutually-exclusive `race` `=>` continuations. |
| **`E-EFF-TX-CONC`** | Error | `P2.0` | `Db.tx` (`!CPS`) invoked inside or across `parallel`/`race`/`timeout` branches (Doc `41` Law `R3`). | Keep `Db.tx` strictly synchronous and non-concurrent; wrap `parallel`/`race` outside `Db.tx`. |

---

## 6. `SimRuntime` DST Verification & Bisimulation Contract

Every law in Class A25 is deterministically testable under `gift test --dst --seed <S>` (Doc `51` & Doc `70` §4) with bit-exact `CausalHash` parity:

1. **Adversarial Cancellation Injection Points (`SimRuntime`):**
   - `DstHarness::inject_cancel(task_id, at_cancel_point_seq, reason)` injects `Cancel` at *every* enumerated `CP-1..CP-4` boundary and asserts zero mid-expression preemption (verifying `CCP-1`).
   - `DstHarness::inject_nested_cancel_during_cleanup(task_id, at_cleanup_tick)` injects a secondary `Cancel` (e.g., `SIGTERM` or outer `timeout`) while a branch is inside `defer`/`compensate`, verifying `MASK-1..3` (cleanup finishes cleanly without aborting mid-frame) and `MASK-5` (artificial sleep exceeding `cleanup_timeout_ms` deterministically escalates to `Halt(CleanupBudgetExhausted)`).
2. **Mandatory Structured Tree Join Oracle (`TREE-JOIN-2`):**
   - After every `parallel`/`race`/`timeout` scope returns in `SimRuntime`, the DST oracle asserts `active_descendant_tasks(scope_id) == 0` and `unreconciled_outbox_rows(scope_id) == 0` before allowing the parent's continuation instruction to step.
3. **Exact-Deadline Fairness (`TF-1`):**
   - `SimRuntime` schedules work completion and `timeout(d)` on the exact same `virtual_time` tick and verifies `P_COMPLETION(1) < P_TIMER(2)` produces bit-identical winner selection across `x86_64` and `aarch64`.

---

## 7. Architecture Decision Records (ADRs) — Rationale & Rejected Alternatives

### ADR-103: Cooperative-Only `CancelPoint`s + Masked Bounded Cleanup Over Preemptive Cancellation or `async Drop`
- **Decision:** Lock pure-code non-preemption (`CCP-1`), explicit `CP-1..CP-4` cancellation points, zero-keyword `defer`/`on_err` + frozen `compensate` under the 4-way outcome matrix, and bounded cancellation masking (`MASK-1..5`).
- **Rejected Alternative A (Preemptive Async Cancellation / Thread Interrupts):** Destroys pure invariant preservation, breaks Zone A totality, and makes deterministic `SimRuntime` replay impossible.
- **Rejected Alternative B (Rust-Style Silent Future Drop + `async Drop` Trait):** Introduces silent partial-future-drop corruption, forces `async Drop` viral complexity into the type system, and cannot express durable Postgres-backed `compensate` Saga unwinding.
- **Rejected Alternative C (Unbounded Uninterruptible Cleanup):** Allows a single hung network call inside `defer` to deadlock `SIGTERM` graceful shutdown indefinitely. Bounded `Masked(b)` with `Halt(CleanupBudgetExhausted)` escalation solves both halves cleanly.

### ADR-104: Mandatory Structured Tree Join + Static `E-CONC-NON-CANCEL-SAFE` Check on `race` Losers
- **Decision:** Forbid detached tasks (`TREE-JOIN-1`), mandate complete recursive loser/sibling drain before any `parallel`/`race`/`timeout` scope exits (`TREE-JOIN-2`), and enforce static `CancelSafe` verification (`E-CONC-NON-CANCEL-SAFE`) for linear/one-shot resources live across `CancelPoint`s inside `race` arms.
- **Rejected Alternative A (Return Immediately on `race` Winner While Draining Losers in Background):** Creates Go-style zombie writes that race with the parent's continuation, breaks linear ownership lifetimes, and violates `PersistedCps` crash-idempotence (Doc `70`).
- **Rejected Alternative B (Runtime-Only Leak Detection for `race` Losers):** Discovers resource/lease leaks only in production under tail-latency races; static `P2.5` `E-CONC-NON-CANCEL-SAFE` catches them deterministically at compile time with zero runtime overhead.

---

## 8. Constitutional & Cross-Spec Compliance Audit (25/25 Laws)

- **Laws 1–3 (Zero-Fear-of-Backend-Complexity, Pure Design Only, Full ADR Preservation):** Complex `P2.5` liveness + `CancelSafe` analysis and `DrainingLosers` state machines live in compiler/runtime; surface syntax stays clean; zero Rust code written; ADR-103 & ADR-104 recorded.
- **Laws 4–8 (Zero `@`, 7 Constructs, 30 Global Keywords, Naming, Clean Operators):** `+0` global keywords, `+0` contextual keywords, `+0` `@` attributes, `+0` EBNF productions (`defer`/`on_err` live in `std.scope`; `compensate`/`parallel`/`race`/`timeout` already frozen in M40 EBNF).
- **Law 9 (Zero Magic Numbers):** All budgets (`cleanup_timeout_ms`, `cleanup_fuel_budget`, `max_nursery_depth`, `loop_cancel_quantum`, `compensate_timeout_ms`, `max_compensate_retries`, `loser_drain_timeout_ms`) live in `gift.toml [limits.conc]` / `[limits.saga]`.
- **Laws 12–19 (Wall 2 TCB, 3-Zone Isolation, MVS-2A, Typestate/CPS, 4-Way Recovery `R1`–`R8`):** `+0 LOC` Wall 2 TCB; Zone A remains 100% cancellation-point-free; 100% aligned with `Ok ⊑ Fail ⊑ Cancel ⊑ Halt`, `R1`–`R8` (Doc `41`), `NurseryScope` / `TF-1` (Doc `51`), and `GSP2` Branch Ledger (Doc `70`).
