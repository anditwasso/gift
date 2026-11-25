# Gift v1.0 — Runtime Execution Model, Structured Concurrency Scheduler & Deterministic Simulation Testing (DST) Engine

> **Document ID:** `51_RUNTIME_SCHEDULER_STRUCTURED_CONCURRENCY_AND_DST_ENGINE.md`  
> **Milestone:** Milestone 37 (Pure Design Only — Zero Rust Implementation)  
> **Status:** Normative Architecture & Formal Runtime Specification  
> **SSOT Alignment Locks:**
> - **25-Point Supreme Audit Constitution** (`00_SUPREME_AUDIT_CONSTITUTION.md`): Laws 1–25 strictly preserved (`+0` global keywords, `+0` `std.*` modules, `+0` Wall-2 TCB LOC, Zero-`@` Surface Law).
> - **Frozen M36 EBNF** (`38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md`): Exact `ParallelExpr` (`parallel { ... }`, `parallel(max: N) for pat in xs { ... }`) and `RaceExpr` (`race { ..., timeout(d) => ... }`) grammar.
> - **Core $\lambda_{\text{Gift}}$ v2 & Recovery Algebra** (`20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md`, `41_AUDIT_OWNERSHIP_TYPESTATE_CPS_AND_RECOVERY_RULES.md`): 4-way outcome lattice $\text{Ok} \sqsubseteq_{\mathcal{O}} \text{Fail} \sqsubseteq_{\mathcal{O}} \text{Cancel} \sqsubseteq_{\mathcal{O}} \text{Halt}$, affine `Cont` with LIFO `Abort(Cont)`, Recovery Laws `R1`–`R8`, `TEN-PAR-1` Rank-2 `'t` tenant brand inheritance.
> - **Cryptographic & Wire Naming Separation Laws** (`21_GOD_TIER_FIRST_CLASS_TEST_AND_DST_DSL.md`, `26_GOD_TIER_V1_TO_V2_EVOLUTION_ROADMAP.md`): SHA-256 exclusively inside Wall 2 TCB (`GFC1 v2`, `GFI1 v2`, `sysroot_sha256`); BLAKE3 exclusively outside Wall 2 (`GFTREC01`, `GSP2`, `GFTSPAN2`, `GFENV1`, `GFTPC001`) with prefix-free domain tags `GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`. `GFTREC01` (`*.gftr`) = production flight-recorder trace; `GSP2` = `PersistedCps<S>` durable checkpoints; `GFTSPAN2` = debug/span symbol table.
> - **M37 PRNG Upgrade Lock (`ChaCha20Rng`):** Superseding earlier M34/M35 `ChaCha8Rng` drafts, Gift v1.0 locks **RFC 8439 20-round `ChaCha20Rng`** as the single normative deterministic PRNG for `SimRuntime`, `TraceCtx` minting, jittered retries, and `spec property`/`simulate` execution, providing full cryptographic stream independence across millions of simulated tasks and fault streams (version-tagged as `rng_algo = 0x01 (ChaCha20)` in `GFTREC01`).

---

## Executive Summary

Most modern languages treat concurrency, production execution, fault testing, and incident debugging as four disconnected worlds: an async runtime with detached background tasks, a flaky integration-test suite with `sleep()` calls, an ad-hoc chaos proxy, and text log files that cannot reproduce a race condition locally.

Gift v1.0 unifies all four into a single, formally specified **Dual-Mode Runtime & Deterministic Simulation Architecture**:

1. **Structured Concurrency (`parallel` / `race`):** Every concurrent task belongs to a lexically scoped `NurseryScope` forming a strict rooted task tree. Detached background spawning does not exist. Cancellation (`Cancel`) is a first-class level in Gift's 4-way outcome lattice ($\text{Ok} \sqsubseteq \text{Fail} \sqsubseteq \text{Cancel} \sqsubseteq \text{Halt}$) that propagates cooperatively down the subtree, drains all losing/sibling tasks to `Quiesced`, and unwinds every `DbTxFrame`, `ScopeLease`, and Saga `CompensateFrame` in strict LIFO order before the parent scope can exit.
2. **Bit-Exact Dual-Mode Parity (`ProdRuntime` on `tokio` $\leftrightarrow$ `SimRuntime`):** The **exact same compiled Gift program** (identical Zone A `core_m0` state transitions and identical Zone B `dist_m2` `PersistedCps<S>` effect machines) executes unmodified on `ProdRuntime` (`tokio` work-stealing scheduler + OS I/O) and on `SimRuntime` (a single-threaded deterministic discrete-event priority queue with seeded `ChaCha20Rng`, virtual monotonic/wall clocks, simulated packet loss/reorder/asymmetric partition, dirty-page `fsync` disk faults, and crash-restart injection) with **100% bit-exact cross-platform reproducibility**.
3. **Production-to-Local Time-Travel Replay (`GFTREC01` $\to$ `gift replay`):** Because every non-deterministic boundary in Gift is mediated through typed effect handlers, a wait-free per-entity ring buffer in production records only compact effect-boundary outcomes into the BLAKE3-chained `GFTREC01` (`*.gftr`) wire format—structurally excluding `Secret<T>` and pseudonymizing `SealedPii<T>` before bytes ever leave the process. Any production failure downloads as a single `.gftr` file and replays locally inside `SimRuntime` with instruction-level time-travel debugging (`step-back`, `goto-tick`, DAP IDE integration) and 1-command `spec simulate` regression export.

---

## 1. Structured Concurrency Semantics (`parallel` / `race`)

### 1.1 Surface Syntax & Core $\lambda_{\text{Gift}}$ v2 Desugaring

Per the frozen M36 Master EBNF (`38_AUDIT_COMPLETE_EBNF_LL2_CONFLICT_FREE_PROOF.md`), Gift v1.0 provides exactly three structured concurrency forms using the two frozen global keywords `parallel` and `race` (plus contextual `timeout` inside `RaceArm`), with zero `async`/`await` coloring and zero detached `spawn`:

```ebnf
ParallelExpr ::= "parallel" ( "(" NamedArgList ")" "for" Pat "in" ExprNoRec Block
                            | "{" ExprList? "}" )
RaceExpr     ::= "race" "{" RaceArm ( "," RaceArm )* ","? "}"
RaceArm      ::= "timeout" "(" Expr ")" "=>" Expr
               | "let" Pat "=" Expr "=>" Expr
               | Expr ( "=>" Expr )?
```

| Surface Form | Result Type & Effect Row | Semantic Contract |
| :--- | :--- | :--- |
| **`parallel { e_1, ..., e_k }`** | `(T_1, ..., T_k) ! (E_1 \| ... \| E_k \| ConcErr)` with $\bigcup \Sigma_i \cup \{\text{Conc}\}$ | Fixed-arity heterogeneous fan-out. Launches $k$ child tasks in a fresh `NurseryScope`. Returns the ordered $k$-tuple iff all $k$ succeed; on first `Fail`/`Cancel`/`Halt`, cancels remaining siblings, drains all $k$ to `Quiesced`, and returns the lattice join. |
| **`parallel(max: N) for pat in xs { body }`** | `Vec<T> ! (E \| ConcErr)` with $\Sigma \cup \{\text{Conc}\}$ | Bounded sliding-window map over finite iterable `xs`. Maintains at most `N` (`N: UInt when N >= 1`) concurrent child tasks in flight. Output `Vec<T>` preserves exact input-index order `0..xs.len()`, independent of completion order. |
| **`race { arm_1, ..., arm_m, timeout(d) => f }`** | `R ! (E_{\text{arms}} \| ConcErr)` with $\Sigma_{\text{arms}} \cup \{\text{Conc}, \text{Clock}\}$ | Competitive first-to-settle selection. All arms (including optional `timeout(d)`) enter a single `NurseryScope`. The winning arm's continuation body runs only **after** all losing arms are signalled `Cancel(SiblingWonRace)` and drained to `Quiesced` (see §1.5). |

**Static Zone & Transaction Restrictions (Enforced at `P2.0` / `P3.0`):**
1. **Zone B+ Only (`E-EFF-ZONE-VIOLATION`):** `parallel` and `race` implicitly require `with Conc` (Zone B `dist_m2`). They are statically forbidden inside Zone A `core_m0` pure functions and `design` `on` transitions.
2. **Forbidden Inside `Db.tx` (`E-EFF-CPS-IN-TX`):** Because `Db.tx` enforces `!CPS` single-connection ACID linearity, spawning a `NurseryScope` inside `with Db.tx(...) { ... }` is a compile-time error. Concurrency orchestrates *around* short ACID transactions, never inside them.
3. **MVS-2A Disjoint Ownership (`[T-PAR-DISJOINT]`):** Across sibling branches of `parallel` or `race`, immutable `let` bindings may be read-shared via zero-copy `CowArc`, while any `var` place or linear `StaleView<D<S>>` token may be accessed by **at most one** branch (`E-MVS-PARALLEL-VAR-RACE` / `E-STATE-STALE-CONSUMED`).
4. **Rank-2 `'t` Tenant Brand Inheritance (`TEN-PAR-1`):** Every child task spawned by `parallel` or `race` automatically inherits the parent's ambient Rank-2 `'t` `Tenant` and `Session<out Role>` capability handle. No child can escape its parent scope or forge a cross-tenant brand (`E-EFF-TENANT-BRAND-MISMATCH`).

---

### 1.2 Exact Task-Tree Ownership & Zero-Orphan Invariant

At runtime, every executing Gift program maintains a strict rooted **Task Ownership Tree** $\mathcal{T} = (V, E, r)$:

```text
                      [Root Request / Workflow Task (TaskId: 1)]
                                         │
                        ┌────────────────┴────────────────┐
                        ▼                                 ▼
              [NurseryScope #10]                 [NurseryScope #11]
              (parallel { a, b })                (race { q1, q2, timeout })
               /               \                  /          |          \
              ▼                 ▼                ▼           ▼           ▼
       [Task 10.1: a]    [Task 10.2: b]   [Task 11.1]  [Task 11.2]  [Timer 11.3]
             │
             ▼
     [NurseryScope #12]
     (parallel(max: 4) for x in xs)
       /    |    |    \
      ▼     ▼    ▼     ▼
    [Slot0][Slot1][Slot2][Slot3]   <-- Strictly <= 4 active children at any tick
```

#### Formal Ownership Structure
Each task node $v \in V$ owns:
- `task_id: TaskId` — Monotonically allocated `u64` (assigned deterministically from parent's `TaskId` + child ordinal in `SimRuntime`; atomic counter in `ProdRuntime`).
- `parent: Option<TaskId>` — Immutable parent link (`None` iff $v = r$).
- `nursery_stack: Vec<NurseryId>` — Active lexically nested `NurseryScope`s owned by $v$.
- `cancel_state: CancelState` — Monotonic state machine (`Running -> Cancelling(CancelReason, u64) -> Unwinding -> Quiesced`).
- `lease_stack: Vec<ScopeLease>` — LIFO stack of affine cleanup leases (`ScopeLease`, `DbTxFrame`, `CompensateFrame`).
- `trace_ctx: TraceCtx` — Child W3C `TraceContext` linked to parent's `span_id`.

#### Task & Nursery Lifecycle State Machine

```text
TASK LIFECYCLE:
  [Created] ──(enqueue)──► [Runnable] ◄──(wake/io_ready)── [Suspended(WaitKind)]
                               │  ▲                                 │
                        (poll) │  │ (yield_now / fuel)      (cancel_signal)
                               ▼  │                                 │
                           [Running] ───────────────────────────────┘
                             │   │
             (normal exit)   │   │ (Cancel / Fail / Halt)
                             ▼   ▼
                         [Unwinding]  (strict LIFO: DbTx ROLLBACK -> ScopeLease -> Compensate)
                             │
                (all children Quiesced & lease_stack empty)
                             ▼
                         [Quiesced]   (terminal; parent Nursery notified)
```

#### Theorem 1.1 (Zero-Orphan & Quiescence Invariant)
> *For every `NurseryScope` $N$ owned by parent task $p$, let $\text{Desc}(N)$ be the set of all tasks transitively created within $N$. At the exact transition where $N$ returns control to $p$ with any outcome $o \in \{\text{Ok}, \text{Fail}, \text{Cancel}, \text{Halt}\}$:*
> 1. $\forall c \in \text{Desc}(N),\; \text{state}(c) = \text{Quiesced}$;
> 2. $\forall c \in \text{Desc}(N),\; \text{lease\_stack}(c) = \emptyset$;
> 3. $\text{active\_children}(N) = 0$.

**Proof Sketch (Structural Induction on Task Tree Depth):**
1. *Base case (leaf task $c$ with no child nurseries):* $c$ cannot transition to `Quiesced` until `Abort(Cont)` drains `lease_stack(c)` in strict LIFO order. `NurseryScope` $N$ awaits `quiesced_count == spawned_count` before exiting.
2. *Inductive step (task $c$ owning nested nursery $N'$):* If $c$ receives `Cancel(reason)` while $N'$ is active, the scheduler synchronously propagates `Cancel(reason)` to all non-`Quiesced` children of $N'$. $c$ remains in `Unwinding` until $N'$ exits; by the inductive hypothesis, all descendants of $N'$ are `Quiesced` with empty lease stacks before $N'$ exits. Only then does $c$ unwind its own `lease_stack(c)` and transition to `Quiesced`, unblocking $N$.
3. *Absence of escape:* Because `std.conc` exports zero detached-spawn APIs and closures passed to `parallel`/`race` cannot outlive the `NurseryScope` frame, no task can ever be reparented outside $N$. $\blacksquare$

---

### 1.3 Cooperative Cancellation Propagation & 4-Way Outcome Lattice

Gift v1.0 models every execution outcome using the total-order **4-Way Outcome Lattice** $(\mathcal{O}, \sqsubseteq_{\mathcal{O}})$ locked in Core $\lambda_{\text{Gift}}$ v2:

$$\text{Ok}(v) \;\sqsubset_{\mathcal{O}}\; \text{Fail}(e) \;\sqsubset_{\mathcal{O}}\; \text{Cancel}(r) \;\sqsubset_{\mathcal{O}}\; \text{Halt}(h)$$

Where:
- **`Ok(v)`** — Normal typed value completion.
- **`Fail(e)`** — Recoverable domain/effect error in the ACI error union `! E_1 | ... | E_n`. Catchable via `catch` and subject to `Retry` / `Compensate`.
- **`Cancel(r)`** — Structured cooperative cancellation with typed `CancelReason`:
  ```gift
  export type CancelReason =
    | ParentFailed
    | SiblingWonRace
    | TimeoutExpired(Duration)
    | ShutdownDrain
    | ScopeAborted
  ```
  `Cancel` is **never** catchable by normal error `catch` handlers (`E-REC-CATCH-CANCEL` if attempted via wildcard error catch); it unconditionally triggers LIFO `Abort(Cont)` unwinding (`DbTxFrame` rollback, `ScopeLease` cleanup, Saga `CompensateFrame`s).
- **`Halt(h)`** — Unrecoverable fault (`TenantIsolationViolation`, `AmbiguousHalt`, `UnwindTimeout`, `HostPanic`, `FuelExhausted`). Strictly non-catchable (`E-REC-CATCH-HALT`); aborts the enclosing scope immediately after best-effort `DbTx` rollback and records a `FaultMarker` in `GFTREC01`.

#### Deterministic Multi-Branch Lattice Join ($\bigsqcup_{\mathcal{O}}$)
When a `parallel` nursery of $k$ branches finishes draining all $k$ children with individual outcomes $(o_0, o_1, \dots, o_{k-1})$, the nursery computes its aggregate outcome deterministically:

1. **All `Ok`:** If $\forall i,\, o_i = \text{Ok}(v_i)$, return $\text{Ok}((v_0, \dots, v_{k-1}))$.
2. **Any `Halt`:** If $\exists i,\, o_i = \text{Halt}(h_i)$, return $\text{Halt}(h_{i^*})$ where $i^* = \min \{ i \mid o_i = \text{Halt}(\_) \}$ (**lowest branch index wins**, eliminating scheduling-order nondeterminism!).
3. **External `Cancel` (Parent-Initiated):** If the nursery itself was cancelled externally (`ShutdownDrain`, outer `TimeoutExpired`, or outer `SiblingWonRace`) and no child `Halt`ed, return $\text{Cancel}(r_{\text{parent}})$.
4. **Child `Fail` (Internal Fan-Out Failure):** If no `Halt` and no external `Cancel`, and $\exists i,\, o_i = \text{Fail}(e_i)$ (causing siblings to receive `Cancel(ParentFailed)`), the nursery **absorbs** the self-induced sibling `Cancel(ParentFailed)` outcomes and returns $\text{Fail}(e_{i^*})$ where $i^* = \min \{ i \mid o_i = \text{Fail}(\_) \}$.

> **Why Lowest-Branch-Index Tie-Breaking Matters:** If branch 0 and branch 1 both fail concurrently on different OS threads in `tokio`, a naive "first-to-arrive wins" nursery would produce non-deterministic error variants. By waiting for all children to quiesce (already required by Zero-Orphan Theorem 1.1) and selecting $i^* = \min \{ i \mid o_i = \text{Fail}(\_) \}$ when multiple branches failed independently before cancellation reached them, `ProdRuntime` and `SimRuntime` guarantee **deterministic error priority**! (Note: if branch 1 failed early and cancelled branch 0 before branch 0 failed, branch 0's outcome is `Cancel(ParentFailed)`, so $i^* = 1$ unambiguously.)

#### Cooperative Cancellation Checkpoints & Unmaskable Cleanup
Cancellation in Gift is **100% cooperative**—tasks are never asynchronously killed mid-instruction (which would corrupt MVS-2A invariants or leak host handles):

1. **Mandatory Poll Points:** Every effect invocation (`Clock.sleep`, `Http.*`, `Db.*`, `Mpmc.*`, `Durable.*`, `Conc.yield_now`) and every Zone B `while`/`for` loop back-edge checks `task.cancel_state` before proceeding. If `Cancelling(r, epoch)`, the task immediately transitions to `Unwinding` and raises `Cancel(r)`.
2. **Unmaskable LIFO `Abort(Cont)`:** Inside `Unwinding`, `DbTxFrame`s roll back, `ScopeLease`s execute in LIFO order, and registered `compensate { ... }` blocks run in fresh `!CPS` `Db.tx` transactions (with `CpsTenantHeader` preserved per Doc 41 `[T-COMP-STALE-SCOPE]`).
3. **Bounded Unwind Budget (`[limits.runtime].cancel_drain_ms`):** Cleanup leases and compensations cannot hang a nursery forever. Each `NurseryScope` enforces a configurable drain deadline (Class 2 default `10_000 ms` in `gift.toml [limits.runtime]`, overridden by Shutdown Phase 2/3 budgets during `SIGTERM`). If a Zone C FFI adapter refuses to yield past `cancel_drain_ms`, the runtime escalates to `Halt(UnwindTimeout(task_id))` and emits a `GFTREC01` `FaultMarker`.

---

### 1.4 Bounded Concurrency (`parallel(max: N) for pat in xs { body }`)

Unbounded fan-out over user-supplied collections is a classic production OOM and connection-pool exhaustion bug. Gift v1.0 makes bounded concurrency a first-class syntax construct:

```gift
export fn settle_batch(invoices: Vec<Invoice>) -> Vec<Receipt> ! (PaymentErr | ConcErr)
  with Conc, Http, Db
{
  parallel(max: 16) for inv in invoices {
    settle_single_invoice(inv)?
  }
}
```

#### Exact Operational Semantics
Let `xs` have length $M = \text{xs.len}()$ and `max: N` have refined type `N: UInt when N >= 1` (statically verified by Tier 1 SMT for constants; guarded by `when N >= 1 else fail ConcErr.InvalidBound` for dynamic values):

1. **Empty Input Fast Path:** If $M = 0$, immediately return `Ok([])` without allocating a nursery or yielding.
2. **Pre-Allocated Indexed Slot Table:** Allocate `results: Vec<Option<T>>` of length $M$ and an active window counter `in_flight = 0`, `next_idx = 0`, `halting = false`.
3. **Sliding-Window Dispatch Loop:**
   - While `next_idx < M && in_flight < N && !halting`:
     - Spawn child task `slot(next_idx)` for item `xs[next_idx]` inside the nursery; increment `in_flight` and `next_idx`.
   - Wait for any active child `slot(idx)` to reach `Quiesced` with outcome `o`:
     - Decrement `in_flight`.
     - If `o == Ok(val)` and `!halting`: store `results[idx] = Some(val)`.
     - If `o == Fail(e)` or `o == Halt(h)` or parent `Cancel(r)` arrives:
       - Set `halting = true` (stop launching any `idx >= next_idx`).
       - Record `(idx, o)` in the failure set.
       - Broadcast `Cancel(ParentFailed)` (or parent reason) to all remaining `in_flight` slots.
4. **Quiescence & Deterministic Result Assembly:**
   - Loop continues until `in_flight == 0` (Zero-Orphan invariant).
   - If `!halting`: unwrap `results` in exact index order `0..M` and return `Ok(results)`.
   - If `halting`: apply the §1.3 multi-branch lattice join $\bigsqcup_{\mathcal{O}}$ over the recorded failure set (lowest `idx` wins ties).
5. **Memory Bound:** At any point in execution, peak live task frames are strictly $\le \min(N, M)$, and peak heap usage is $O(M \cdot \text{sizeof}(T) + N \cdot \text{sizeof}(\text{TaskFrame}))$.

---

### 1.5 Timeout Fairness & Deterministic `race` Resolution

```gift
export fn quote_with_deadline(req: QuoteReq) -> Quote ! (QuoteErr | ConcErr)
  with Conc, Clock, Http
{
  race {
    let primary = fetch_primary_lp(req) => primary,
    let backup  = fetch_backup_lp(req)  => backup,
    timeout(250ms) => fail QuoteErr.AllProvidersTimedOut,
  }
}
```

#### Formal `race` Execution Protocol (4-Phase Settlement)
1. **Phase 1 — Simultaneous Arm Launch:** The nursery spawns one child task per expression arm ($0 \dots m-1$). If a `timeout(dur)` arm is present, the runtime computes `deadline = Clock.mono_now() + dur` **once** before arm launch and registers a timer event on `MonoTime`.
2. **Phase 2 — Winner Election & Timeout Fairness Law:**
   - **Rule TF-1 (Work Beats Timeout on Same Tick):** If a work arm $i$ settles (`Ok` or `Fail`) at logical tick $t$ and `timeout(dur)` expires at the **exact same logical tick $t$**, **work arm $i$ strictly wins**. A timer arm only wins if no work arm has settled at or before `deadline`.
   - **Rule TF-2 (Work-vs-Work Same-Tick Tie-Breaking):** If two or more work arms settle at the exact same logical tick $t$:
     - In `SimRuntime`, selection is governed by `SimConfig.race_tie_break`:
       - `SeededFair` (default in `spec simulate`): draws uniformly from the nursery's dedicated `ChaCha20Rng` sub-stream so DST explores every possible winner interleaving across seeds while remaining 100% reproducible for a given seed.
       - `ArmOrder` (default in `gift replay` when deterministic tie resolution is fixed by recorded `EventStream`): lowest arm index wins.
     - In `ProdRuntime` (`tokio`), `race` uses a per-nursery round-robin/fair poll offset seeded from the task's local PRNG to prevent arm-0 starvation while recording the winning `arm_idx` into `GFTREC01` `EventStream`.
   - **Rule TF-3 (`Fail` vs. `Ok` Settlement):** A work arm that exits with `Fail(e)` *settles* the race (immediately cancelling siblings and returning `Fail(e)` via the arm's body, unless the user explicitly handles the error inside the arm expression with `catch`). To implement "first `Ok` wins, ignore `Fail`s unless all fail", use `std.conc.Hedge.after(...)` (Doc 34).
3. **Phase 3 — Mandatory Loser Cancellation & Drain:**
   - The winning arm's result `w` is parked in the nursery frame.
   - All other arms receive `Cancel(SiblingWonRace)` (or `Cancel(TimeoutExpired(dur))` if the timer won).
   - The nursery blocks until **every** losing arm transitions to `Quiesced` (guaranteeing zero zombie HTTP/DB work and zero double-commits after a winner is chosen).
   - *Escalation rule:* If a losing arm encounters `Halt(h)` while unwinding, `Halt` dominates the lattice ($\text{Ok}/\text{Fail} \sqsubset_{\mathcal{O}} \text{Halt}$) and the `race` exits with `Halt(h)`.
4. **Phase 4 — Winner Continuation Execution:**
   - Only after all losers are `Quiesced` does the `=> body` continuation of the winning arm execute in the parent task's context (so the continuation has full exclusive access to parent `var` bindings without aliasing any losing arm!).

---

## 2. Production (`tokio`) vs. `SimRuntime` Bit-Exact Dual-Mode Parity

### 2.1 Single-Binary Dual-Mode Architecture (Zero Recompilation)

A core architectural principle of Gift v1.0 is that **you never write "mockable" business logic or swap out your domain code for tests**. The compiler lowers every Gift program into:
- **Zone A (`core_m0`):** Pure, `#![no_std]`, zero-`alloc`, zero-`unsafe` state transition functions (`step(&State, &mut StepScratch) -> StepDecision`).
- **Zone B (`dist_m2`):** Effect-polymorphic `PersistedCps<S>` state machines that suspend at typed effect boundaries (`Clock`, `Rng`, `Conc`, `Http`, `Db`, `Durable`, `Observe`, `Config`) and yield an algebraic `EffectRequest` to the ambient `RuntimeKernel`.
- **Zone C (`app_host`):** Two interchangeable `RuntimeKernel` implementations linked behind the exact same sealed Layer L3/L4 trait boundary:
  1. **`ProdRuntime` (`rt-prod`):** Backed by `tokio` multi-threaded work-stealing executor, `axum`, `sqlx` (Postgres + RLS), `reqwest`, OS monotonic/wall clocks, `OsRng`, and `opentelemetry-rust`.
  2. **`SimRuntime` (`rt-sim`):** Single-threaded deterministic discrete-event simulator with `EventPQ`, seeded `ChaCha20Rng`, `SimClock`, `SimNetMesh`, `SimMemDb` + `SimFs`, and `SimObserve`.

```text
                    ┌──────────────────────────────────────────┐
                    │      Compiled Gift v1.0 Application      │
                    │  Zone A (core_m0) + Zone B (PersistedCps)│
                    │   Zero OS syscalls · Zero HashMap/Instant │
                    └────────────────────┬─────────────────────┘
                                         │
                        Sealed RuntimeKernel Effect ABI (L3/L4)
                 { Conc, Clock, Rng, Db, Http/Net, Durable, Observe, Config }
                                         │
                 ┌───────────────────────┴───────────────────────┐
                 ▼                                               ▼
  ┌──────────────────────────────┐               ┌──────────────────────────────┐
  │     ProdRuntime (rt-prod)    │               │      SimRuntime (rt-sim)     │
  ├──────────────────────────────┤               ├──────────────────────────────┤
  │ • tokio work-stealing pool   │               │ • Single-thread EventPQ      │
  │ • CLOCK_MONOTONIC / REALTIME │               │ • Virtual MonoTime + Skew    │
  │ • OsRng / getrandom          │               │ • Hierarchical ChaCha20Rng   │
  │ • sqlx Postgres + RLS        │               │ • SimMemDb + SimFs (fsync)   │
  │ • reqwest / TCP sockets      │               │ • SimNetMesh (loss/part/ack) │
  │ • GFTREC01 rtrb RingBuffer   │─── *.gftr ───►│ • ReplayHostDriver (1:1)     │
  └──────────────────────────────┘               └──────────────────────────────┘
```

### 2.2 Exhaustive Dual-Mode Parity Matrix

| Runtime Subsystem | `ProdRuntime` (`tokio` Production) | `SimRuntime` (Deterministic Simulation) | Determinism & Parity Guarantee |
| :--- | :--- | :--- | :--- |
| **Task Scheduler** | `tokio` multi-threaded work-stealing runtime with structured `NurseryScope` wrapper | Single-threaded discrete-event `EventPQ` ordered by `(logical_tick: u64, seq_id: u64)` | Identical `NurseryScope` state machine, LIFO unwind order, and lowest-index failure join. |
| **Monotonic Clock (`MonoTime`)** | OS `CLOCK_MONOTONIC` (nanosecond `u64`) | Virtual `sim_clock_ns: u64` advancing in $O(1)$ leaps to next `EventPQ` entry | Strictly non-decreasing `u64` ns; 30-day `sleep`/cron windows simulate in `< 1 ms`. |
| **Wall Clock (`WallTime`)** | OS `CLOCK_REALTIME` (UTC epoch ns) | Per-node `sim_clock_ns + node_skew_ns(node_id)` with configurable NTP drift/step-jumps | Tests daylight-saving/NTP backward jumps without breaking `MonoTime` timers. |
| **PRNG (`std.crypto` / `Rng`)** | `OsRng` (production crypto) / seeded `ChaCha20Rng` (jittered retries from `(wf_id, step)`) | Hierarchical RFC 8439 **`ChaCha20Rng`** keyed via BLAKE3 from `root_seed` | Bit-exact jitter, `TraceCtx`, and fault draws; zero cross-actor RNG perturbation. |
| **Collections & Iteration** | `BTreeMap` / `BoundedMap` (`HashMap` banned in compiler/runtime) | Identical `BTreeMap` / `BoundedMap` | Zero `RandomState` hash-seed iteration drift across runs or architectures. |
| **Network (`Http` / `Events`)** | `reqwest` / `axum` / real TCP/TLS sockets | `SimNetMesh` in-memory packet router with per-link latency, loss, dup, reorder, partition, `commit-ack` drop | Identical `HttpErr` / `NetErr` error taxonomy and `IdempotencyKey` wire headers. |
| **Database & Storage (`Db`)** | `sqlx` Postgres with mandatory RLS (`SET LOCAL app.tenant_id`) + WAL `fsync` | `SimMemDb` (MVCC + identical RLS enforcement + SQLite/PG semantics) over `SimFs` dirty-page buffer | Models uncommitted dirty pages lost on `SIGKILL`, `fsync` stalls, and `Serializable` conflicts. |
| **Durable CPS (`PersistedCps`)** | `GSP2` checkpoints in Postgres + `DurableLease` fencing tokens | Identical `GSP2` CBOR serialization into `SimMemDb` + lease expiry/crash takeover | Bit-exact `GSP2` checkpoint bytes; crash-restart tests exact production resume path. |
| **Observability (`Observe`)** | `opentelemetry-rust` + non-blocking `rtrb` ring buffer | `SimObserve` with `ChaCha20Rng`-minted W3C `TraceCtx` + cardinality assertion | Adding/removing `Observe` spans never alters scheduler or actor `ChaCha20Rng` streams. |
| **Config & Secrets (`Config`)** | Loaded once from `ENV`/`/run/secrets` at boot, frozen `Arc<C>` | Deterministic `SimConfigHandler(BTreeMap)` injected from `spec simulate` fixture | Zero host environment variable leakage into simulation. |
| **Graceful Shutdown** | `SIGTERM`/`SIGINT` $\to$ 5-phase `ShutdownCoordinator` (`GIFT_SHUTDOWN_GRACE_MS`) | `SimHarness.inject_sigterm(at_tick, grace_ms)` running identical 5-phase drain | Deterministically fuzzes mid-drain HTTP/TX/CPS/E2-outbox edge cases. |

---

### 2.3 `SimRuntime` Discrete-Event Kernel Architecture

#### 2.3.1 Canonical Event Priority Queue (`EventPQ`)
`SimRuntime` executes as a pure single-threaded event loop over a binary min-heap `EventPQ`:

```text
SimEventKey := (
  logical_tick : u64,   // Primary sort key: virtual nanoseconds since epoch 0
  priority     : u8,    // Tie-break class: 0 = Fault/Crash, 1 = WorkReady/IO, 2 = Timer/Timeout
  seq_id       : u64,   // Monotonically increasing enqueue counter (guarantees strict total order)
)
```

Notice how `priority: u8` directly enforces **Timeout Fairness Rule TF-1** at the kernel level: if a work completion (`priority = 1`) and a `timeout(d)` (`priority = 2`) occur at the exact same `logical_tick`, the work completion is **always** dequeued and processed first!

Each step of the simulation loop:
1. Pops the minimum `(key, SimEvent)` from `EventPQ`.
2. Advances `sim_clock_ns = key.logical_tick` (asserting `key.logical_tick >= prev_clock_ns`).
3. Dispatches `SimEvent` (`TaskPoll(task_id)`, `NetDeliver(pkt_id)`, `DiskFsyncComplete(op_id)`, `TimerFire(timer_id)`, `NodeCrash(node_id)`, `NodeRestart(node_id)`, `SigtermInject(node_id, grace_ms)`).
4. Runs the target task synchronously until its next suspension point (`EffectRequest`, `yield_now`, or `Quiesced`), enforcing Zone B step fuel limits (`[limits.sim].max_poll_fuel`).
5. Evaluates all active `spec` invariants (`must`, `forbid`, `conserves`, `unique`) immediately after every `core_m0` `step()` and `Db.tx` commit, halting on the exact violating tick.

#### 2.3.2 Seeded `ChaCha20Rng` (RFC 8439) Hierarchical Stream Isolation
A notorious failure mode in naive simulators is **PRNG coupling**: adding a single debug log or changing one actor's retry count shifts every subsequent random number for all other actors, breaking trace comparison and shrinking.

`SimRuntime` eliminates PRNG coupling via **Hierarchical BLAKE3-Derived `ChaCha20Rng` Streams**:

```text
root_key   = BLAKE3("GIFT:SIM:ROOT_RNG:V1\0" || root_seed_le64 || config_digest_32)
sub_key(D) = BLAKE3("GIFT:SIM:STREAM:V1\0"   || parent_key_32  || domain_tag || entity_id_le64)
```

| Stream Domain Tag | Parent | Entity ID | Purpose |
| :--- | :--- | :--- | :--- |
| `"SCHED"` | `root_key` | `0` | Scheduler tie-breaking (`SeededFair` race/runnable selection) |
| `"NET"` | `root_key` | `(src_node << 32) \| dst_node` | Per-directed-link packet latency, loss, duplication, reorder |
| `"DISK"` | `root_key` | `node_id` | `SimFs` `fsync` latency, dirty-page flush ordering, `EIO` faults |
| `"CLOCK"` | `root_key` | `node_id` | Per-node `WallTime` drift ($\pm\text{ppm}$) and NTP step jumps |
| `"TASK"` | `root_key` | `task_id` | Task-local `Rng` effect draws and jittered retry backoffs |
| `"TRACE"` | `root_key` | `task_id` | W3C `TraceCtx` (`trace_id` / `span_id`) minting (100% isolated from `"TASK"`) |

Because every `ChaCha20Rng` instance is initialized with its own 256-bit `sub_key` and counter `0`, and `ChaCha20` (RFC 8439, 20 rounds) is a cryptographically strong PRF, all streams are statistically independent and invariant to unrelated instrumentation.

#### 2.3.3 Fault-Injection Engine (`Chaos` Model)
`SimRuntime` natively models the 4 hardest classes of real-world distributed failures:

1. **Simulated Network (`SimNetMesh`):**
   - **Packet Loss & Duplication:** Independent Bernoulli/Gilbert-Elliott bursty drop (`drop_prob`) and duplication (`dup_prob`, testing idempotent receivers).
   - **Out-of-Order Delivery:** Per-link randomized delivery delay (`base_ms + jitter_ms`) without FIFO TCP assumptions across distinct connections.
   - **Asymmetric Partitions:** Directed adjacency matrix `LinkState[A][B] ∈ { Up, DropAll, Slow(ms), Corrupt }`, allowing `A -> B` to succeed while `B -> A` drops packets (the classic split-brain trigger).
   - **Commit-ACK Drop (`commit_ack_drop`):** The server executes and `fsync`s the `Db.tx` or `E2.Outbox` write, then `SimNetMesh` drops the response packet before it reaches the client—directly testing Gift's 5-level Idempotency Lattice, `ReconcilableE2`, and `OpaqueNonIdempotentE2 -> AmbiguousHalt`.
2. **Simulated Disk & `fsync` Faults (`SimFs` + `SimMemDb`):**
   - Every write enters a per-node volatile `DirtyPageCache` (ordered map of page writes).
   - `fsync()` schedules a `DiskFsyncComplete` event after simulated storage latency and atomically promotes pages from `DirtyPageCache` to `DurableDiskImage`.
   - **Un-fsynced Reordering & Partial Flush:** Before `fsync()`, `SimFs` may randomly flush any subset of dirty pages to `DurableDiskImage` (modeling OS page-cache writeback). On `NodeCrash`, `DirtyPageCache` is wiped instantaneously—catching any missing `fsync` or WAL ordering bug!
   - **I/O Error Injection:** Configurable `EIO` / `ENOSPC` / `fsync_stall_ms` faults to verify clean `DbErr` propagation and `CircuitBreaker` tripping.
3. **Crash-Restart & Process Fault Injection:**
   - **Hard Crash (`SIGKILL`):** Immediately drops all volatile `Task` frames, in-memory `Mpmc` channels, and `DirtyPageCache` on `node_id`. On `NodeRestart(node_id)` at `tick + restart_delay`, the node boots solely from `DurableDiskImage` (`GSP2` checkpoints + `SimMemDb` WAL), re-acquires `DurableLease`s (incrementing `fence_token`), and resumes `PersistedCps<S>` workflows.
   - **Graceful Shutdown (`SIGTERM`):** Invokes the exact same 5-phase `ShutdownCoordinator` as production (Ingress Fence $\to$ HTTP/`Db.tx` drain $\to$ `PersistedCps` checkpoint & lease release $\to$ `E2` outbox settlement $\to$ `Observe` flush).
   - **Process Freeze / GC Pause (`pause_node(node_id, dur)`):** Suspends all `TaskPoll` events on `node_id` for `dur` while virtual clocks on peer nodes advance—forcing `DurableLease` expiry and verifying stale-worker fencing (`fence_token` CAS rejection).

---

### 2.4 Bit-Exact Reproducibility Proof & Determinism Guardrails

#### Theorem 2.1 (Bit-Exact Cross-Platform Reproducibility)
> *For any compiled Gift v1.0 artifact with fixed `build_hash`, root seed `S: u64`, `SimConfig`, and `initial_state_hash`, executing `SimRuntime` on any supported target (`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `aarch64-apple-darwin`) produces bit-for-bit identical:*
> 1. *Sequence of `(logical_tick, task_id, decision_tag, state_hash_after)` transitions;*
> 2. *Final `SimMemDb` / `DurableDiskImage` BLAKE3 digest;*
> 3. *Emitted `GFTREC01` trace file (byte-for-byte identical).*

**5 Mandatory Determinism Guardrails Enforced by the Compiler & Build System:**
1. **Zero Floating-Point Non-Determinism in Scheduler:** All `SimRuntime` clocks, latencies, jitter distributions, and fault probabilities use exact integer/fixed-point arithmetic (`u64` nanoseconds, `u32` parts-per-billion `[0, 1_000_000_000]`). Zero `f64` transcendental ops (`sin`/`ln`/`pow`) in the scheduling kernel (log-normal/exponential sampling uses a fixed integer lookup table over `ChaCha20Rng` `u64` outputs).
2. **Zero Hash-Order Non-Determinism:** Workspace `clippy::disallowed_types` bans `std::collections::HashMap` and `HashSet` across all compiler, runtime, and simulation crates; all maps/sets are `BTreeMap`/`BoundedMap` with deterministic `Ord`.
3. **Zero Pointer-Address Leakage:** Casting pointers to integers for hashing or tie-breaking is forbidden (`-F unsafe_code` in Zones A/B and `SimRuntime`).
4. **Canonical Wire Serialization:** Every state hash and `GFTREC01` frame uses RFC 8949 Canonical CBOR (sorted map keys, minimal integer encodings, deterministic floats where present) hashed with BLAKE3-256.
5. **Pinned Unicode & Build Reproducibility:** Unicode normalization/grapheme tables are pinned to `unicode_ver = "16.0.0"` and verified in the `GFTREC01` header.

#### `ddmin_dst` Causal-Cone Shrinking
When a `spec simulate` run fails an invariant at tick $T_{\text{fail}}$ (e.g., after 50,000 simulated events), `SimRuntime` runs **`ddmin_dst`**:
1. Extracts the **fault-event tape** $F = [(t_1, \text{fault}_1), \dots, (t_k, \text{fault}_k)]$ (injected drops, `commit-ack` drops, crashes, partitions, clock jumps) plus the minimal client command sequence.
2. Applies binary delta-debugging (`ddmin`) over $F$, testing candidate sub-tapes in `SimRuntime` while preserving the exact `root_seed` for surviving events.
3. Prunes any causal subtree whose tasks never interacted with the failing entity's `state_hash` (causal-cone slicing).
4. Emits a **1-minimal `GFTREC01` file** (typically 3–12 fault events) and an optional `spec simulate` regression snippet that reproduces the bug in `< 20 ms`.

---

## 3. `GFTREC01` Production-to-Local Time-Travel Replay

### 3.1 Formal Wire Format Specification (`*.gftr`, Magic `GFTREC01` v1)

Every `GFTREC01` file is a self-contained, cryptographically chained binary stream designed for zero-copy streaming capture in production and sub-150ms random-access time-travel in local IDEs.

#### 3.1.1 File Layout Overview
```text
┌─────────────────────────────────────────────────────────────────────────┐
│ Fixed File Header (96 bytes, Little-Endian)                             │
├─────────────────────────────────────────────────────────────────────────┤
│ HeaderExt Frame (Length-prefixed Canonical CBOR + 32B BLAKE3 checksum)  │
│   { config_digest, unicode_ver, rng_algo, scrubbed_sim_config, ... }    │
├─────────────────────────────────────────────────────────────────────────┤
│ Stream Frame 0  (typically Stream 0x01: InitialSnapshot keyframe)       │
│ Stream Frame 1  (interleaved 0x02 Event / 0x03 HostOutcome / 0x04 Fault)│
│ ...                                                                     │
│ Stream Frame K  (periodic 0x01 Snapshot keyframes every N events)       │
├─────────────────────────────────────────────────────────────────────────┤
│ FooterFrame (64 bytes): frame_count, total_ticks, chain_hash, magic_end │
└─────────────────────────────────────────────────────────────────────────┘
```

#### 3.1.2 Exact 96-Byte Fixed File Header

| Byte Offset | Size | Field Name | Type | Description |
| :---: | :---: | :--- | :--- | :--- |
| `0..8` | 8 B | `magic` | `[u8; 8]` | Literal ASCII `"GFTREC01"` (`0x47 46 54 52 45 43 30 31`) |
| `8..10` | 2 B | `version` | `u16 LE` | Wire format version (`1` for Gift v1.0) |
| `10..12` | 2 B | `flags` | `u16 LE` | Bit 0: `FLAG_ZSTD` (payloads Zstd-compressed); Bit 1: `FLAG_SCRUBBED` (must be `1` for prod exports); Bit 2: `FLAG_TRUNCATED_RING` (ring wrapped, starts at latest keyframe) |
| `12..13` | 1 B | `rng_algo` | `u8` | `0x01` = RFC 8439 `ChaCha20` (normative M37 lock) |
| `13..16` | 3 B | `reserved` | `[u8; 3]` | Must be `0x00 0x00 0x00` |
| `16..48` | 32 B | `build_hash` | `[u8; 32]` | BLAKE3 digest of compiled Gift binary + `GFTSPAN2` table (`E-RPL-BUILD-MISMATCH` on drift) |
| `48..56` | 8 B | `epoch_id` | `u64 LE` | Deployment / cluster epoch identifier |
| `56..64` | 8 B | `root_seed` | `u64 LE` | `ChaCha20Rng` root seed (`0` if captured from live `ProdRuntime` with explicit `HostOutcomes`) |
| `64..96` | 32 B | `design_id_hash` | `[u8; 32]` | BLAKE3(`"GIFT:REC:DESIGN:V1\0" || canonical_design_qname`) |

Immediately following byte 96 is the `HeaderExt` CBOR frame containing:
- `initial_state_hash: [u8; 32]`
- `config_digest: [u8; 32]`
- `unicode_ver: Text` (`"16.0.0"`)
- `scrubbed_sim_config: SimConfig` (non-secret runtime limits & feature flags)
- `capture_trigger: CaptureTrigger` (`Fault | SloTail | Explicit | Sigterm | DstFailure`)

#### 3.1.3 Per-Frame Envelope & BLAKE3 Integrity Chaining
Every stream frame uses a uniform 48-byte envelope + variable payload:

| Offset | Size | Field | Description |
| :---: | :---: | :--- | :--- |
| `0..1` | 1 B | `stream_id` | `0x01` `InitialSnapshot`, `0x02` `EventStream`, `0x03` `HostOutcomes`, `0x04` `FaultMarkers` |
| `1..4` | 3 B | `frame_flags` | Compression/keyframe flags |
| `4..8` | 4 B | `payload_len` | Byte length of Canonical CBOR payload (`<= gift.toml [limits.recorder].max_frame_bytes`) |
| `8..16` | 8 B | `logical_tick` | Strictly non-decreasing virtual/monotonic nanosecond tick |
| `16..48` | 32 B | `frame_mac` | `BLAKE3("GIFT:REC:FRAME:V1\0" || prev_frame_mac || stream_id || logical_tick_le64 || payload_bytes)` |
| `48..48+L` | `L` B | `payload` | RFC 8949 Canonical CBOR encoded record (optionally Zstd-compressed if `FLAG_ZSTD`) |

Because `frame_mac` chains `prev_frame_mac`, any bit-flip, reordering, or mid-stream tampering is detected instantaneously on load (`E-RPL-CORRUPT-TRACE`).

#### 3.1.4 The 4 Interleaved Monotonic-Tick Streams

| Stream ID | Name | Canonical CBOR Schema | Role in Deterministic Replay |
| :---: | :--- | :--- | :--- |
| **`0x01`** | **`InitialSnapshot`** | `{ snap_seq, state_cbor, state_hash, cps_frames: Vec<Gsp2Frame>, cas_blobs: Map<Digest32, Bytes>, nursery_tree }` | Hydrates exact pre-window `State`, in-flight `PersistedCps<S>` continuations, and `NurseryScope` tree. Emitted at start and periodically as keyframes for $O(1)$ time-travel seek. |
| **`0x02`** | **`EventStream`** | `{ seq, logical_tick, task_id, trace_ctx, event_kind, event_cbor, state_hash_before, decision_tag, state_hash_after }` | Captures every domain `Event`, scheduler wake/race-winner decision (`arm_idx`), and pre/post `core_m0` state hashes for step-by-step divergence verification (`E-RPL-DIVERGENCE`). |
| **`0x03`** | **`HostOutcomes`** | `{ call_id, task_id, logical_tick, adapter_id, op_id, request_digest, outcome: Ok(cbor) \| Err(HostFailure) \| Panic(HostPanicErr), sim_clock_ns, wall_clock_ns, rng_draw? }` | Records every Zone C external boundary (`Db`, `Http`, `Clock`, `Rng`, `HostCall`). During replay, `ReplayHostDriver` serves these exact outcomes without touching any live network or database. |
| **`0x04`** | **`FaultMarkers`** | `{ logical_tick, task_id, marker: AmbiguousHalt \| StepRejectAnomaly \| SagaCompensateStart \| SagaCompensateFail \| CancelPropagated \| SigtermInjected \| LeaseExpired \| HostPanic \| InvariantViolation, detail_cbor }` | Indexes high-signal incident boundaries so `gift replay --break-at-fault` jumps directly to the triggering tick. |

---

### 3.2 Deterministic Event-Boundary Capture in Production

Recording every CPU instruction in production is prohibitively slow. Gift achieves **< 1.5% CPU overhead** and **100% instruction-level reproducibility** by exploiting **Zone A/B Determinism**:

1. **Boundary-Only Capture Law:** Since Zone A (`core_m0`) and Zone B (`dist_m2` compiled code) are 100% deterministic functions of their inputs, the flight recorder **never** traces internal expressions, loops, or local variables. It intercepts **only**:
   - Ingress commands & `EventStream` dispatches;
   - Zone C `HostCall` outcomes (`Db` query results, `Http` responses, `WallTime`/`MonoTime` reads, `OsRng` draws);
   - Non-deterministic `tokio` scheduling choices (specifically `race` winning `arm_idx` and `Mpmc` wake order).
2. **Wait-Free Per-Entity Ring Buffer (`rtrb` SPSC):**
   - Each active entity/worker shard writes serialized frames into a fixed-capacity in-memory SPSC ring buffer (`gift.toml [limits.recorder].ring_bytes`, Class 2 default `4 MiB`).
   - **Non-Blocking Guarantee:** If the ring buffer fills, the oldest pre-keyframe frames are overwritten in-place; the recorder **never** blocks `core_m0` or `Db.tx` (`E-OBS-BLOCKING-TX` structurally impossible).
   - Every `keyframe_interval_events` (default `512`), a lightweight `InitialSnapshot` keyframe is appended so that even after ring wrap (`FLAG_TRUNCATED_RING = 1`), the surviving suffix window is 100% self-contained and replayable.
3. **Flush Triggers:**
   - **Automatic Fault Dump:** Any `FaultMarker` (`AmbiguousHalt`, `HostPanic`, `InvariantViolation`, `StepRejectAnomaly`, `SagaCompensateFail`) atomically freezes a copy of the ring buffer and flushes it asynchronously to object storage / local incident sink after scrubbing.
   - **SLO Tail & Shutdown Dump:** Optional p99.9 latency trigger or `SIGTERM` Phase 5 flush.

---

### 3.3 Compile-Time & Wire-Level PII / Secret Redaction (`Secret<T>` & `SealedPii<T>`)

A flight recorder that leaks API keys, passwords, or raw customer PII into developer laptops is a catastrophic security vulnerability. Gift enforces a **3-Layer Zero-Leak Guarantee**:

#### Layer 1: Compile-Time `Secret<T>` Structural Non-Interference
- `Secret<T>` implements `!Persist`, `!Codec`, `!Display`, and `!ObsSafe` (`E-SEC-001`, `E-IFC-SECRET-LEAK`).
- Consequently, `Secret<T>` can **never** appear inside `State`, `Event`, `PersistedCps<S>`, or `Observe` records—so Streams `0x01`, `0x02`, and `0x04` are **statically guaranteed** to contain zero `Secret<T>` bytes.
- At Zone C `HostCall` boundaries (Stream `0x03`, e.g., an outbound `Http` request carrying an `Authorization: Bearer <Secret<Str>>` header), the recorder interceptor computes `request_digest = BLAKE3("GIFT:REC:REQ:V1\0" || canonical_req_bytes)` in-memory, **strips all `Secret<T>` fields**, zeroes temporary buffers (`compiler_fence(SeqCst)`), and writes **only** `request_digest`—never the secret bytes!

#### Layer 2: `SealedPii<T, Subject, Purpose>` & Ephemeral Keyed Pseudonymization
- Fields typed `SealedPii<T, Subject, Purpose>` (`std.bitemporal`, `GFENV1`) are already AEAD-encrypted ciphertext envelopes whose plaintext cannot be read without the production KMS key.
- For unsealed PII fields declared under `[privacy.scrub]` in `gift.toml` (zero `@pii` attributes—preserving Law 4!), the recorder applies deterministic field-level scrubbing **in-process before flush**, using a per-incident ephemeral 256-bit key `K_inc` (generated from `OsRng` at dump time and immediately zeroed after the `.gftr` file closes):

| Scrub Policy (`gift.toml`) | Transformation | Properties Preserved for Replay |
| :--- | :--- | :--- |
| **`Hash`** (default for IDs/emails) | `BLAKE3("GIFT:REC:PII_SCRUB:V1\0" \|\| K_inc \|\| field_bytes)` formatted to exact original byte length / alphabet | Preserves **equality (`a == b`)**, **join keys**, **`BoundedStr<N>` length invariants**, and **uniqueness checks** while being cryptographically irreversible once `K_inc` is discarded. |
| **`Mask`** (display strings) | Replaces characters with deterministic mask (`"***"`) preserving exact `BoundedStr<N>` length | Preserves length refinements and non-empty checks. |
| **`Drop`** (freeform notes) | Replaces payload with `""` or `None` (only valid on `T?` or unconstrained `Text`) | Zero residual entropy. |

> **State-Hash Consistency Under Scrubbing:** Because `GFTREC01` computes `state_hash_after` on the *scrubbed* canonical view when `FLAG_SCRUBBED = 1` (using a dedicated `state_hash_scrubbed` projection that hashes `SealedPii` envelopes and scrubbed fields identically in both production flush and local replay), local `gift replay --verify-hashes` verifies **100% bit-exact execution** without ever needing production KMS keys or raw PII!

#### Layer 3: Replay-Time IDE Rendering
In `gift debug --replay <file.gftr>`, `GFTSPAN2`'s `LocalVarMapSection` tags every `Secret<T>` (`is_secret = true`) and `SealedPii<T>` (`is_pii = true`) local so the DAP watch panel renders `<Redacted:Secret<T>>` and `<Redacted:SealedPii<T>>` verbatim.

---

### 3.4 `gift replay` Time-Travel Debugging & Regression Workflow

#### CLI Interface
```text
gift replay <incident.gftr>
  [--verify-hashes]            # Assert bit-exact state_hash_after on every EventStream step
  [--break-at-fault]           # Fast-forward directly to first FaultMarker tick
  [--step-to <tick>]           # Jump to exact logical_tick and print State + NurseryTree
  [--ide]                      # Launch DAP server (GSP2 + GFTSPAN2) for VS Code / JetBrains time-travel
  [--shrink]                   # Run ddmin_dst to minimize the incident to a minimal fault tape
  [--to-dst-test <path.gift>]  # Export minimized trace as a permanent `spec simulate` regression test
  [--diff <other.gftr>]        # Pinpoint exact first tick where two traces diverge (regression bisect)
```

#### Step-by-Step Replay Hydration & Execution Pipeline
1. **Integrity & Binary Parity Check:**
   - Validates `GFTREC01` magic, version, `FooterFrame` BLAKE3 chain (`E-RPL-CORRUPT-TRACE`), `unicode_ver`, and `build_hash` against the local compiled binary + `GFTSPAN2` symbol table (`E-RPL-BUILD-MISMATCH`, with hint to fetch the matching build via `git checkout` or OCI artifact cache).
2. **State Hydration:**
   - Loads Stream `0x01` (`InitialSnapshot`) into `SimRuntime` (`SimMemDb`, `PersistedCps<S>` frames, `NurseryScope` tree) and asserts `BLAKE3(hydrated_state) == header_ext.initial_state_hash`.
3. **`ReplayHostDriver` Deterministic Stubbing:**
   - Replaces live Zone C adapters (`Db`, `Http`, `Clock`, `Rng`) with `ReplayHostDriver` backed by Stream `0x03` (`HostOutcomes`).
   - Whenever the replayed Gift program issues a `HostCall(adapter_id, op_id, req)`, `ReplayHostDriver` verifies `(adapter_id, op_id, request_digest)` matches the next recorded entry for `task_id` and returns the exact recorded `Ok(cbor)` / `Err(HostFailure)` / `Panic(HostPanicErr)` at the exact recorded `(sim_clock_ns, wall_clock_ns)`.
   - **Divergence Detection (`E-RPL-DIVERGENCE`):** If the replayed code issues a mismatched `HostCall` or computes a `state_hash_after` differing from Stream `0x02`, replay halts immediately and prints a structural diff of the exact Gift source line (via `GFTSPAN2`) and field delta.
4. **Time-Travel Mechanics (`step-back`, `reverse-continue`, `goto-tick`):**
   - `SimRuntime` indexes all `InitialSnapshot` keyframes in `incident.gftr` (plus on-demand in-memory snapshots every 128 ticks during interactive debugging).
   - Jumping backward to any tick $t$ seeks to the nearest preceding keyframe $t_k \le t$ and deterministically fast-forwards $t - t_k$ ticks (`<= 150 ms` p50 target).
   - Because `GFTSPAN2` maps Rust symbols, `_sN` locals, and `PersistedCps` yield variants back to Gift source names, the developer steps backward across `parallel` branches, `race` cancellations, `Db.tx` rollbacks, and `PersistedCps` awaits as if debugging a single-threaded script.
5. **1-Command Regression Export (`--to-dst-test`):**
   - Combines `--shrink` (`ddmin_dst`) with code generation to emit a self-contained `spec simulate "..."` test block in Gift syntax—turning every production incident into a permanent CI-gated `Evidence::Dst` regression test.

---

## 4. Diagnostic Catalog, `gift.toml` Limits & Constitutional Audit

### 4.1 Runtime, Concurrency & Replay Diagnostics (Zero Collision with M36 Catalog)

All compile-time diagnostics integrate cleanly into Gift's `gift.diag.v1` JSON schema (`44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md`); runtime/CLI diagnostics use dedicated `E-RPL-*` and `E-CONC-*` codes:

| Code | Severity | Phase / Layer | Condition & Remedy |
| :--- | :---: | :---: | :--- |
| **`E-EFF-CPS-IN-TX`** | Error | `P3.0` (`L2`) | `parallel` or `race` invoked inside `!CPS` `with Db.tx(...)`. Move concurrency outside the transaction boundary. |
| **`E-MVS-PARALLEL-VAR-RACE`** | Error | `P4` (`L2`) | Two sibling branches in `parallel`/`race` mutably capture or alias the same `var` place. Partition via `split_at_mut` or return values. |
| **`E-STATE-STALE-CONSUMED`** | Error | `P2.5` (`L2`) | Linear `StaleView<D<S>>` reentered in multiple `parallel` branches or twice along the same path. |
| **`E-EFF-TENANT-BRAND-MISMATCH`** | Error | `P2.0` (`L2`) | Task closure attempts to capture or return a handle branded with a foreign Rank-2 `'t` tenant. |
| **`E-REC-CATCH-CANCEL`** | Error | `P3.0` (`L2`) | Attempt to intercept `Cancel` via `catch` (bypassing structured LIFO unwind). Use `compensate` or `ScopeLease`. |
| **`E-REC-CATCH-HALT`** | Error | `P3.0` (`L2`) | Attempt to catch unrecoverable `Halt`. |
| **`E-CONC-ZERO-BOUND`** | Error | `P6` (`L2`) | `parallel(max: N)` statically proven `N == 0` (violates `N: UInt when N >= 1`). |
| **`E-SEC-001` / `E-IFC-SECRET-LEAK`** | Error | `P3.0` (`L2`) | `Secret<T>` or unsealed `SealedPii<T>` flows into `State`, `Event`, `PersistedCps<S>`, or `Observe`. |
| **`E-RPL-CORRUPT-TRACE`** | Error | `L5` (`CLI`) | `GFTREC01` magic, version, or BLAKE3 `frame_mac` chain verification failed. |
| **`E-RPL-BUILD-MISMATCH`** | Error | `L5` (`CLI`) | `GFTREC01` `build_hash` or `unicode_ver` mismatches local binary / `GFTSPAN2` table. |
| **`E-RPL-DIVERGENCE`** | Error | `L5` (`CLI`) | Replayed `state_hash_after` or `HostCall` `(adapter_id, op_id, request_digest)` diverged from `GFTREC01`. |

### 4.2 Class 2 Configurable Limits (`gift.toml`, Law 9 Compliance)

Per Supreme Constitution Law 9 (Zero Arbitrary / Magic-Number Limits), every operational bound below is a configurable Class 2 default in `gift.toml` (only Class 1 physical/mathematical/protocol laws such as the 96-byte `GFTREC01` fixed header and RFC 8439 `ChaCha20` remain immutable):

```toml
[limits.runtime]
cancel_drain_ms          = 10_000   # Max LIFO unwind drain before Halt(UnwindTimeout)
shutdown_grace_ms        = 25_000   # 5-phase SIGTERM ShutdownCoordinator total budget
default_parallel_max     = 64       # Advisory default when tooling suggests bounded fan-out

[limits.sim]
max_poll_fuel            = 1_000_000 # Zone B loop-edge fuel per single EventPQ poll
max_sim_ticks            = 86_400_000_000_000 # Default 24h virtual horizon (ns)
race_tie_break           = "seeded_fair"      # "seeded_fair" | "arm_order"

[limits.recorder]
ring_bytes               = 4_194_304 # 4 MiB wait-free SPSC ring buffer per shard
keyframe_interval_events = 512       # InitialSnapshot keyframe cadence for O(1) seek
max_frame_bytes          = 16_777_216 # 16 MiB CBOR frame DoS cap
compression              = "zstd"    # "zstd" | "none"

[privacy.scrub]
default_policy           = "hash"    # "hash" | "mask" | "drop" (ephemeral keyed BLAKE3)
```

### 4.3 Supreme Audit Constitution & Residual Risk Ledger (Laws 11, 12, 13, 14, 19)

| Constitution Check | Status | Verification Summary |
| :--- | :---: | :--- |
| **Law 4, 5, 6 (Zero-`@`, 7 Constructs, 30 Keywords)** | **PASS** | Uses only frozen `parallel`, `race`, and contextual `timeout` + `gift.toml [privacy.scrub]`. `+0` keywords, `+0` `@`. |
| **Law 9 (Zero Magic Numbers)** | **PASS** | All ring capacities, drain budgets, and fuel caps live in `gift.toml [limits.*]`. |
| **Law 12 (Wall 2 TCB Hygiene)** | **PASS** | `+0 LOC` added to Wall 2 `gift-verifier`; BLAKE3 stays strictly outside Wall 2. |
| **Law 13 (Evidence Lattice)** | **PASS** | `SimRuntime` / `gift replay` / `ddmin_dst` emit strictly **`Evidence::Dst`**—never `Evidence::Proven`. |
| **Law 14 (3-Zone & Mode 3 IFC)** | **PASS** | `parallel`/`race` forbidden in Zone A; `Secret<T>`/`SealedPii<T>` structurally excluded or pseudonymized in `GFTREC01`. |
| **Law 19 (4-Way Recovery Algebra)** | **PASS** | `Cancel` sits cleanly in $\text{Ok} \sqsubset \text{Fail} \sqsubset \text{Cancel} \sqsubset \text{Halt}$ with deterministic lowest-index join and LIFO `Abort(Cont)`. |

#### Honest Residual Risk Ledger (Law 11)
1. **Zone C `unsafe` FFI / Kernel Hang:** If an external C/Rust FFI adapter blocks an OS thread indefinitely in a kernel syscall without respecting cancellation, `ProdRuntime` cannot preempt the OS thread without leaking it; `cancel_drain_ms` escalates cleanly to `Halt(UnwindTimeout)` and relies on process supervision / graceful drain.
2. **External Oracle Divergence During Live Capture:** `GFTREC01` captures what external services *returned* to the Gift process, guaranteeing 100% faithful replay of the Gift process itself—not the internal state of third-party banks or APIs. Reconciling external drift remains the responsibility of Gift's `ReconcilableE2` / `std.reconcile` sagas.
3. **Host Hardware / Bit-Flip Faults:** Bit-exact `SimRuntime` reproducibility assumes non-faulty CPU/RAM hardware; corrupted trace files on disk are detected fail-closed via `GFTREC01` BLAKE3 frame chaining (`E-RPL-CORRUPT-TRACE`).
