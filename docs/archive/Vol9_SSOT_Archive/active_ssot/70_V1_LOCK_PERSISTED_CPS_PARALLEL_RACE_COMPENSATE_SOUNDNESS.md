# 70. Gift v1.0 Irreversible Lock A6b: `PersistedCps` × `parallel` × `race` × `compensate` × Crash-Restart Operational Soundness

> **Milestone 39 — Pure Design Specification Only (Zero Rust Implementation)**  
> **Document Role:** Irreversible v1.0 Formal Operational Semantics, `GSP2` Branch Ledger Wire/Postgres Contract, Crash-Recovery Automaton, and `SimRuntime` DST Bisimulation Proof for Structured Durable Concurrency (`PersistedCps` × `parallel` × `race` × `compensate`).  
> **Normative Upstream Dependencies:** Doc `17` (`E-REC-*` Diagnostic Constitution), Doc `18` (`IDEMP-1..3`, `TEN-PAR-1`, `TEN-CPS-3`), Doc `20` (Core $\lambda_{\text{Gift}}$ v2 Outcome & Idempotency Lattices), Doc `51` (`SimRuntime` & `GFTREC01`), Doc `52` (Frozen 30 `std.*` Unified Signatures), Doc `58` (`GSP2` Wire Frame, Postgres DDL, Canonical Lock Ordering & `CommittedOk -> Compensated` Tombstones), `ADR-029`, `ADR-032`, `ADR-034`, `ADR-067`.  
> **Constitution Invariants Preserved:**
> - **Zero `@` / Frozen 30 Keywords / 7 Constructs (Laws 4–6):** Zero new global keywords; `parallel`, `race`, `compensate`, `timeout` remain within the locked M30/M36 surface syntax (`-> T ! E with Eff`, zero `@` attributes).
> - **Cryptographic & Wire Hygiene (Laws 12 & HC-03/NC-04):** `BLAKE3` exclusively outside Wall 2 with null-terminated ASCII domain prefixes `GIFT:CPS:<KIND>:V1\0`; `GSP2` = `PersistedCps<S>` checkpoints exclusively; `GSP2` Region 1 `CpsTenantHeader` remains byte-identical at **160 bytes** (zero header size breakage from Doc `58`). `+0 LOC` Wall 2 TCB.
> - **Zero Magic Numbers (Law 9):** All operational ceilings (`max_parallel_branches`, `max_scope_nesting_depth`, `max_compensate_frames`, `loser_drain_timeout_secs`, `comp_retry_backoff_ms`) live in `gift.toml [limits.durable]`; only Class 1 wire/protocol constants are fixed.
> - **Honest CAP/FLP/Two-Generals Boundary (Law 11):** Explicitly separates provable single-leader Postgres CAS + idempotent compensation guarantees from irreducible external-observer ambiguity (`OpaqueNonIdempotentE2 -> AMBIGUOUS_HALT`).

---

## 1. Problem Statement: Irreversible Problem A6b & The Hardest Distributed Edge Cases

When a durable workflow (`PersistedCps<S>`) forks concurrent sub-computations via `parallel { ... }` or `race { ... }` and any branch commits durable side effects (`Db.tx` mutations or `E2` outbox effects) guarded by `compensate { ... }`, **four subsystems collide simultaneously**:
1. **Selective CPS Suspension (`GSP2`)** — the workflow may suspend and resume across arbitrary pods and rolling epochs.
2. **Structured Concurrency (`parallel` / `race` / `timeout`)** — sibling branches execute concurrently with disjoint linear ownership ($\Gamma_1 \bowtie \Gamma_2$, `E-MEM-LINEAR-SPLIT`) and mandatory lexical join/drain before scope exit.
3. **4-Way Outcome & Saga Compensation Algebra (`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`)** — failure or cancellation of one branch must deterministically unwind committed side effects in sibling branches strictly in reverse LIFO order.
4. **Crash-Restart & Network Partitions (`SIGKILL`, OOM, Lease Expiry, Lost Commit-Ack, In-Flight HTTP)** — a pod can die between *any* two machine instructions, *between* an external HTTP 200 OK and a Postgres `COMMIT`, or *halfway through* executing a `compensate` stack.

If this intersection is underspecified in v1.0, fixing it later requires breaking `GSP2` wire frames, PostgreSQL schemas, and user-facing `compensate` semantics. Problem A6b therefore locks the exact operational soundness of the two hardest distributed edge cases:

### 1.1 Edge Case 1: `parallel { branch_a(), branch_b() }` × Committed Compensation × Sibling Failure / Mid-Flight Crash

```gift
fn fulfill_order(order_id: OrderId, sku: SkuId, amount: Money<Usd>)
  -> Receipt ! FulfillErr with Durable + Db + Payment + Inventory + Observe
{
  let (charge_id, hold_id) = parallel {
    let c = Payment.charge(order_id, amount)?
      compensate { Payment.refund(c) }
    c
  ,
    let h = Inventory.reserve(order_id, sku)?
      compensate { Inventory.release(h) }
    h
  }
  Receipt.new(order_id, charge_id, hold_id)
}
```

**Adversarial Interleavings That Must Be 100% Sound:**
- **Case 1A (Sibling `Fail` After Commit):** `branch_a` (`Payment.charge`) commits (`Committed`) and pushes `Payment.refund(c)` onto its branch compensation stack $\Sigma_0$. Milliseconds later, `branch_b` (`Inventory.reserve`) returns `Fail(.OutOfStock)`. The `parallel` scope MUST NOT return `Fail(.OutOfStock)` until `branch_a`'s `Payment.refund(c)` has durably succeeded (and any `Db.tx(idempotency:)` row committed by `branch_a` has been atomically tombstoned `CommittedOk -> Compensated`).
- **Case 1B (Mid-Flight Pod Crash at Any Micro-Boundary):** The pod is `SIGKILL`'d:
  - *(i) After `branch_a` commits, while `branch_b` is still `Running`*: On restart, a new pod MUST NOT re-execute `branch_a` (double-charging the customer!). It must observe `branch_a = Committed` in the `GSP2` Branch Ledger and resume only `branch_b`.
  - *(ii) After `branch_b` records `Failed`, before `branch_a`'s compensation starts*: On restart, the new pod MUST see `scope_state = Compensating`, skip forward execution of both branches, and run `Payment.refund(c)`.
  - *(iii) Mid-compensation (after `Payment.refund(c)` hits the payment gateway, before Postgres records `Compensated`)*: On restart, the new pod MUST replay `Payment.refund(c)` using the **exact same deterministic idempotency key** `k_comp = BLAKE3("GIFT:CPS:COMP:KEY:V1\0" || ...)`, guaranteeing **effectively-once** refund.
- **Case 1C (Partial Multi-Step Branch + Nested Scope):** `branch_a` executes step `a1` (committed + `comp_a1`), then step `a2` (committed + `comp_a2`), then `branch_b` fails while `branch_a` is mid-step `a3`. `branch_a` must cancel `a3` (fencing any `DISPATCHING` outbox row), then unwind `comp_a2` strictly before `comp_a1` (reverse LIFO), and if `branch_a` itself contained a nested `parallel`/`race`, the inner scope's committed branches must unwind completely before `branch_a`'s preceding steps unwind.
- **Case 1D (`Halt` Escalation — Law R8):** If `branch_b` encounters `Halt(h)` (e.g., `OpaqueNonIdempotentE2` `AMBIGUOUS_HALT` or `TenantIsolationViolation`), `Halt` dominates `Fail` and `Cancel` (`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`). The scope transitions immediately to `Halted`, freezes all remaining compensation stacks (never blindly compensating past an ambiguous external boundary), and alerts operators via `GFAUDIT1`.

### 1.2 Edge Case 2: `race { provider_a(), provider_b(), timeout(5s) }` × Pre-Commit Winner Crash × Losing Branch In-Flight HTTP

```gift
fn quote_and_lock_fx(req: FxReq)
  -> FxLock ! FxErr with Durable + FxProviderA + FxProviderB + Clock
{
  race {
    let lock_a = FxProviderA.lock_rate(req)?
      compensate { FxProviderA.void_lock(lock_a) }
    lock_a
  ,
    let lock_b = FxProviderB.lock_rate(req)?
      compensate { FxProviderB.void_lock(lock_b) }
    lock_b
  ,
    timeout(5.secs()) => fail .QuoteTimedOut
  }
}
```

**Adversarial Interleavings That Must Be 100% Sound:**
- **Case 2A (Winner Finishes, Pod Crashes *Before* Persisting `scope_winner`):** `provider_a` receives HTTP `200 OK` from `FxProviderA.lock_rate`, then the pod crashes **before** executing the Postgres `scope_winner = 0` CAS.
  - *Hazard if naive:* On restart, the new pod doesn't know `provider_a` already locked a rate; it re-runs `race`, `provider_b` wins, and `provider_a`'s locked rate leaks forever (or `provider_a` gets called twice without idempotency!).
  - *Required Guarantee:* Every `E2` call inside `PersistedCps` is fenced in `gift_outbox` (`PENDING -> DISPATCHING(fence_token)`) **before** any socket write. On restart, recovery reconciles `provider_a`'s `DISPATCHING` outbox row *before* re-entering the race loop:
    - If `provider_a` is `IdempotentE2` or `ReconcilableE2` and reconciliation discovers it already committed externally, `provider_a`'s branch row transitions to `Committed` and competes for (or wins) the `scope_winner` CAS without a duplicate side effect; if `provider_b` or `timeout` already won the CAS while `provider_a` was crashed, `provider_a`'s discovered external lock is **automatically compensated** via `FxProviderA.void_lock(lock_a)`!
    - If `provider_a` is `OpaqueNonIdempotentE2`, `DISPATCHING` recovery halts fail-closed into `AMBIGUOUS_HALT` (`Halted`) rather than risking a silent double-lock or leaked side effect.
- **Case 2B (Loser Already Sent External HTTP Request Before Losing the Race):** `provider_a` wins the atomic Postgres CAS `scope_winner = 0`, while `provider_b` had *already* sent its HTTP `POST /lock_rate` request over the wire (`DISPATCHING` or `ACKED`).
  - *Hazard if naive:* Dropping `provider_b`'s future/task (like Rust `tokio::select!`) abandons the in-flight HTTP request; `FxProviderB` commits the lock on its server while Gift returns `lock_a`, leaving an orphaned financial commitment at Provider B.
  - *Required Guarantee:* `race` MUST NEVER return `lock_a` immediately upon `scope_winner = 0`. Instead, `scope_state` enters **`DrainingLosers`**, transitioning every losing branch $j \neq 0$ to `Cancelling`:
    1. All `PENDING` outbox rows owned by branch $j$ are atomically marked `CANCELLED` in Postgres (never dispatched).
    2. All `DISPATCHING` outbox rows owned by branch $j$ are fenced and reconciled (`IdempotentE2` cancellation/reconciliation or `ReconcilableE2.reconcile(client_ref)`).
    3. If reconciliation reveals the external request landed (or branch $j$ had already `ACKED` one or more steps), branch $j$ executes its registered `compensate` stack in strict reverse LIFO order (`FxProviderB.void_lock(lock_b)`) before transitioning to `Compensated`.
    4. Only when **all** losing branches $j \neq w$ reach terminal `{Cancelled, Compensated}` does the `race` scope transition to `Completed(winner = 0)` and return `lock_a` to the parent continuation.
- **Case 2C (`timeout(5s)` Exact-Deadline Tie & Crash Across Deadline):** `timeout(d)` is compiled as a deterministic virtual branch at index $k = \text{num\_value\_branches}$ whose wakeup timestamp `deadline_at = scope_created_at + d` is persisted at scope creation (never re-computed from `now()` on crash-restart!). If the pod crashes for 10 seconds and restarts after `deadline_at`, the `timeout` branch is immediately eligible to attempt `scope_winner = k` CAS — unless a value branch already won `scope_winner` prior to the crash. At exact equality `t == deadline_at`, `SimRuntime` breaks ties deterministically via `P_COMPLETION(1) < P_TIMER(2)`.

---

## 2. The Durable Structured-Concurrency Log (`GSP2` Branch Ledger)

To make `parallel` and `race` crash-safe across arbitrary pod deaths, every structured concurrency scope inside `PersistedCps` is backed by a **normalized, RLS-enforced, fenced PostgreSQL Branch Ledger** paired with a compact authenticated summary inside the `GSP2` checkpoint frame.

### 2.1 Deterministic Identifiers & Domain-Separated `BLAKE3` Keys

Zero random UUIDs are ever generated for scopes, branches, or compensation steps; every identifier is a **pure deterministic function** of the workflow execution path so that crash-restart and `SimRuntime` DST produce bit-identical keys:

| Identifier | Wire Type | Exact Deterministic Formula (`BLAKE3`, Domain-Separated) |
| :--- | :--- | :--- |
| `scope_id` | `[u8; 32]` | `BLAKE3("GIFT:CPS:SCOPE:V1\0" \|\| workflow_id[16] \|\| parent_scope_id[32] \|\| le32(lexical_site_id) \|\| le64(loop_iter))` (`parent_scope_id = [0u8; 32]` for root scope) |
| `branch_idx` | `u16` | Fixed lexical source order `0, 1, ..., k-1` for value branches; `k` for `timeout(d)` branch in `race` (if present). Never hash-ordered or pointer-ordered. |
| `comp_step` | `u32` | Strictly monotonic 0-based counter per `(scope_id, branch_idx)` incremented on each committed `compensate` registration (`0, 1, 2, ...`). Unwound in strict descending order `n-1, n-2, ..., 0`. |
| `k_comp` (Compensation Idempotency Key) | `[u8; 32]` (wire hex/base32 `gcomp_<base32>`) | `BLAKE3("GIFT:CPS:COMP:KEY:V1\0" \|\| workflow_id[16] \|\| scope_id[32] \|\| le16(branch_idx) \|\| le32(comp_step))` |
| `k_branch_step` (Forward Branch E2 Key) | `[u8; 32]` (wire `gstep_<base32>`) | `BLAKE3("GIFT:CPS:STEP:KEY:V1\0" \|\| workflow_id[16] \|\| scope_id[32] \|\| le16(branch_idx) \|\| le32(step_seq))` |

> **Why Deterministic `scope_id` Matters for Crash-Restart:** If a pod crashes *after* inserting `gift_cps_scopes` for a `parallel` block and *before* updating the parent `gift_cps_checkpoints.gsp2_frame`, the recovering pod replays the deterministic entry into `lexical_site_id`, computes the **exact same** `scope_id`, performs `INSERT ... ON CONFLICT DO NOTHING`, and immediately attaches to the existing durable ledger rows without duplicating any branch!

### 2.2 Exact `GSP2` Wire Frame Compatibility (Zero Header Breakage from Doc `58`)

The 160-byte `CpsTenantHeader` from Doc `58` §1.2 is **100% preserved**:
- **`flags` byte (`0x05`)**: Allocate previously reserved `bit 3` (`0x08`) as **`HAS_CONC_SCOPE_LEDGER`** (`bits 4..7` remain `0`, enforced by `E-RT-GSP2-RESERVED-FLAGS`).
- **Region 2 `GFCBOR1` Top-Level Map**: Add optional integer key **`6 => active_scope_ref`** (present iff `flags & 0x08 != 0`):
  ```text
  6 => active_scope_ref: {
         1: active_scope_id (bstr[32]),   // Deepest active parallel/race scope_id
         2: scope_kind      (u8: 1 = Parallel, 2 = Race),
         3: scope_depth     (u16, 1..=[limits.durable].max_scope_nesting_depth),
         4: ledger_digest   (bstr[32])    // BLAKE3("GIFT:CPS:LEDGER:DIGEST:V1\0" || canonical branch states)
       }
  ```
- **Authentication:** Because `mac_blake3_keyed_32B` (Region 3) authenticates every byte of Region 1 (`flags`) and Region 2 (`active_scope_ref`), no attacker or buggy worker can strip or forge an active concurrency scope reference on resume.

### 2.3 Complete PostgreSQL DDL for the `GSP2` Branch Ledger

All tables enforce `ENABLE ROW LEVEL SECURITY` + `FORCE ROW LEVEL SECURITY` + explicit `WHERE tenant_id = $1`, extending Doc `58` §2.1:

```sql
-- 1. Structured Concurrency Scope Header (1 row per active or completed parallel/race scope)
CREATE TABLE gift_cps_scopes (
  tenant_id          UUID        NOT NULL,
  workflow_id        UUID        NOT NULL,
  scope_id           BYTEA       NOT NULL CHECK (octet_length(scope_id) = 32),
  parent_scope_id    BYTEA       NOT NULL CHECK (octet_length(parent_scope_id) = 32), -- 32x 0x00 for root
  parent_branch_idx  SMALLINT,                         -- NULL for root scope; >= 0 for nested scopes
  scope_kind         TEXT        NOT NULL CHECK (scope_kind IN ('Parallel', 'Race')),
  scope_state        TEXT        NOT NULL
                     CHECK (scope_state IN (
                       'Running',
                       'DrainingLosers',               -- Race winner locked; draining losing branches
                       'Compensating',                 -- Parallel failed/cancelled; unwinding committed branches
                       'Completed',                    -- All branches joined (Parallel) or winner+losers drained (Race)
                       'FailedCompensated',            -- Terminal Fail/Cancel after 100% LIFO compensation
                       'Halted'                        -- Terminal Halt (Law R8: compensation frozen)
                     )),
  branch_count       SMALLINT    NOT NULL CHECK (branch_count >= 1),
  winner_branch_idx  SMALLINT,                         -- Set ONCE via atomic CAS in Race; NULL in Parallel
  deadline_at        TIMESTAMPTZ,                      -- Persisted absolute deadline for Race timeout(d)
  terminal_err_cbor  BYTEA,                            -- GFCBOR1 encoded Fail(e) / Cancel / Halt(h) payload
  fence_token        BIGINT      NOT NULL CHECK (fence_token >= 1),
  created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at         TIMESTAMPTZ NOT NULL DEFAULT now(),

  PRIMARY KEY (tenant_id, workflow_id, scope_id),
  FOREIGN KEY (tenant_id, workflow_id)
    REFERENCES gift_cps_checkpoints (tenant_id, workflow_id) ON DELETE CASCADE,
  CONSTRAINT chk_race_winner_valid CHECK (
    (scope_kind = 'Parallel' AND winner_branch_idx IS NULL) OR
    (scope_kind = 'Race'     AND (winner_branch_idx IS NULL OR (winner_branch_idx >= 0 AND winner_branch_idx < branch_count)))
  )
);

-- 2. Per-Branch Deterministic Execution & State Ledger
CREATE TABLE gift_cps_branches (
  tenant_id          UUID        NOT NULL,
  workflow_id        UUID        NOT NULL,
  scope_id           BYTEA       NOT NULL CHECK (octet_length(scope_id) = 32),
  branch_idx         SMALLINT    NOT NULL CHECK (branch_idx >= 0),
  branch_kind        TEXT        NOT NULL CHECK (branch_kind IN ('Value', 'Timeout')),
  state              TEXT        NOT NULL
                     CHECK (state IN (
                       'Running',                      -- Active or suspended at a branch-local yield
                       'Committed',                    -- Branch finished Ok(v); result_cbor populated
                       'Failed',                       -- Branch terminated Fail(e); err_cbor populated
                       'Cancelling',                   -- Cancellation requested; draining in-flight E2 / child scopes
                       'Cancelled',                    -- Terminal: cancelled with zero committed compensations
                       'Compensating',                 -- Unwinding branch-local LIFO compensate stack
                       'Compensated',                  -- Terminal: 100% of committed compensations completed
                       'Halted'                        -- Terminal: Law R8 Halt (ambiguous E2 or invariant violation)
                     )),
  branch_pc          INTEGER     NOT NULL DEFAULT 0 CHECK (branch_pc >= 0),
  branch_locals_cbor BYTEA       NOT NULL DEFAULT '\xA0'::bytea, -- Empty GFCBOR1 map {}
  result_cbor        BYTEA,                            -- Populated iff state = 'Committed'
  err_cbor           BYTEA,                            -- Populated iff state IN ('Failed', 'Halted')
  fence_token        BIGINT      NOT NULL CHECK (fence_token >= 1),
  updated_at         TIMESTAMPTZ NOT NULL DEFAULT now(),

  PRIMARY KEY (tenant_id, workflow_id, scope_id, branch_idx),
  FOREIGN KEY (tenant_id, workflow_id, scope_id)
    REFERENCES gift_cps_scopes (tenant_id, workflow_id, scope_id) ON DELETE CASCADE
);

-- 3. Durable Branch-Local LIFO Compensation Stack
CREATE TABLE gift_cps_compensations (
  tenant_id          UUID        NOT NULL,
  workflow_id        UUID        NOT NULL,
  scope_id           BYTEA       NOT NULL CHECK (octet_length(scope_id) = 32),
  branch_idx         SMALLINT    NOT NULL CHECK (branch_idx >= 0),
  comp_step          INTEGER     NOT NULL CHECK (comp_step >= 0), -- 0, 1, 2...; unwound DESC
  comp_idem_key      TEXT        NOT NULL,             -- "gcomp_" || base32(BLAKE3(...))
  epoch_id           BIGINT      NOT NULL CHECK (epoch_id >= 1),
  action_id          TEXT        NOT NULL,             -- CompensateRegistry symbol for epoch_id
  orig_idem_key      TEXT,                             -- Optional: links Db.tx(idempotency:) row for tombstone
  args_cbor          BYTEA       NOT NULL,             -- Self-contained GFCBOR1 args for action_id
  status             TEXT        NOT NULL DEFAULT 'Pending'
                     CHECK (status IN ('Pending', 'Dispatching', 'Compensated', 'Halted')),
  attempt_count      INTEGER     NOT NULL DEFAULT 0 CHECK (attempt_count >= 0),
  last_error         TEXT,
  fence_token        BIGINT      NOT NULL CHECK (fence_token >= 1),
  created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at         TIMESTAMPTZ NOT NULL DEFAULT now(),

  PRIMARY KEY (tenant_id, workflow_id, scope_id, branch_idx, comp_step),
  UNIQUE (tenant_id, comp_idem_key),
  FOREIGN KEY (tenant_id, workflow_id, scope_id, branch_idx)
    REFERENCES gift_cps_branches (tenant_id, workflow_id, scope_id, branch_idx) ON DELETE CASCADE
);

-- 4. Extension to Doc 58 `gift_outbox`: Bind Outbox Rows to (scope_id, branch_idx) & Allow 'CANCELLED'
ALTER TABLE gift_outbox
  ADD COLUMN scope_id   BYTEA    CHECK (scope_id IS NULL OR octet_length(scope_id) = 32),
  ADD COLUMN branch_idx SMALLINT CHECK (branch_idx IS NULL OR branch_idx >= 0);

-- Extend gift_outbox.status CHECK to include 'CANCELLED' (atomically aborted before dispatch):
-- CHECK (status IN ('PENDING', 'DISPATCHING', 'ACKED', 'CANCELLED', 'AMBIGUOUS_HALT', 'DLQ'))

CREATE INDEX idx_gift_outbox_scope_branch
  ON gift_outbox (tenant_id, workflow_id, scope_id, branch_idx)
  WHERE scope_id IS NOT NULL AND status IN ('PENDING', 'DISPATCHING');

-- Mandatory RLS on all three new tables (identical pattern to Doc 58 §2.1):
ALTER TABLE gift_cps_scopes        ENABLE ROW LEVEL SECURITY;
ALTER TABLE gift_cps_scopes        FORCE  ROW LEVEL SECURITY;
ALTER TABLE gift_cps_branches      ENABLE ROW LEVEL SECURITY;
ALTER TABLE gift_cps_branches      FORCE  ROW LEVEL SECURITY;
ALTER TABLE gift_cps_compensations ENABLE ROW LEVEL SECURITY;
ALTER TABLE gift_cps_compensations FORCE  ROW LEVEL SECURITY;

CREATE POLICY gift_cps_scopes_rls ON gift_cps_scopes
  USING (tenant_id = current_setting('gift.tenant_id', true)::uuid)
  WITH CHECK (tenant_id = current_setting('gift.tenant_id', true)::uuid);
CREATE POLICY gift_cps_branches_rls ON gift_cps_branches
  USING (tenant_id = current_setting('gift.tenant_id', true)::uuid)
  WITH CHECK (tenant_id = current_setting('gift.tenant_id', true)::uuid);
CREATE POLICY gift_cps_compensations_rls ON gift_cps_compensations
  USING (tenant_id = current_setting('gift.tenant_id', true)::uuid)
  WITH CHECK (tenant_id = current_setting('gift.tenant_id', true)::uuid);
```

### 2.4 Canonical Lock Ordering Integration (Deadlock-Free with Doc `58` §2.2)

To preserve Doc `58` §2.2's **Cyclic Deadlock Freedom Theorem**, every SQL transaction touching the Branch Ledger acquires locks in strictly ascending canonical order:
1. `gift_cps_checkpoints` keyed by `(tenant_id, workflow_id)` (workflow lease fence)
2. `gift_cps_scopes` keyed by `(tenant_id, workflow_id, scope_id)` (outer scope before inner scope)
3. `gift_cps_branches` keyed by `(tenant_id, workflow_id, scope_id, branch_idx ASC)`
4. `gift_cps_compensations` keyed by `(tenant_id, workflow_id, scope_id, branch_idx ASC, comp_step DESC)`
5. `gift_outbox` keyed by `(tenant_id, outbox_id ASC)`
6. `gift_entity_<design>` and `gift_idempotency` per Doc `58` §2.2 canonical `(tenant_id, entity_type_hash, id)` order.

Because every transaction acquires locks along this strict total order, **PostgreSQL deadlock (`40P01`) between concurrent branch completions, loser cancellation, and compensation unwind is structurally impossible**.

---

## 3. Formal Operational Semantics & Crash-Recovery Automaton

### 3.1 Monotone Branch State Lattice (Zero Backward Edges)

Every branch row in `gift_cps_branches` moves strictly forward along a **finite acyclic DAG** (height 4):

```text
                       +---> Committed ----(scope abort / lost race)---+
                       |                                               |
                       |                                               v
  [init] --> Running --+---> Failed -------(has prior comps?)---> Compensating ---> Compensated
                       |                                               |               (terminal)
                       +---> Cancelling ---(zero committed comps)------+---> Cancelled
                       |        |                                      |     (terminal)
                       |        +----------(>=1 committed comp)--------+
                       |                                               |
                       +-----------------(Law R8 / Ambiguous E2)-------+---> Halted
                                                                             (terminal)
```

**Core 5-State Projection:** The 5 canonical ledger states are `{Running, Committed, Failed, Cancelled, Compensated}`; `Cancelling` and `Compensating` are durable in-flight transition states that make crash-restart resumable without re-running forward code, and `Halted` is the Law R8 absorbing state. **No transition ever returns to `Running`.**

### 3.2 Small-Step Machine Configuration ($\lambda_{\text{Gift}}^{\text{CPS-Conc}}$)

Define a durable execution configuration as a 5-tuple:
$$\mathcal{C} = \langle \mathcal{W}, \mathcal{S}, \mathcal{B}, \mathcal{K}, \mathcal{O}, \mathcal{I}, \tau, \phi \rangle$$
where:
- $\mathcal{W}$: `gift_cps_checkpoints` row `(workflow_id, status, fence_token = \phi, gsp2_frame)`.
- $\mathcal{S}$: `gift_cps_scopes` map `scope_id -> (kind, state, winner?, deadline?, fence)`.
- $\mathcal{B}$: `gift_cps_branches` map `(scope_id, i) -> (state, pc, locals, res?, err?)`.
- $\mathcal{K}$: `gift_cps_compensations` stack `(scope_id, i) -> [c_0, c_1, ..., c_{m-1}]` where each $c_r = (\text{step}=r, k_{\text{comp}}, \text{action\_id}, \text{orig\_key?}, \text{args}, \text{status})$.
- $\mathcal{O}$: `gift_outbox` rows tagged with `(scope_id, i, status, fence)`.
- $\mathcal{I}$: `gift_idempotency` 5-state ledger (`Pending | CommittedOk | CommittedFail | Compensated | Halted`).
- $\tau \in \mathbb{N}$: Monotonic logical/virtual clock (in `SimRuntime`) or database wall clock (in production).
- $\phi \in \mathbb{N}^+$: Active worker lease `fence_token`.

### 3.3 Core Reduction Rules

All durable state transitions execute inside a fenced PostgreSQL transaction asserting `fence_token = \phi`:

1. **`[E-SCOPE-FORK]` (Idempotent Scope Creation — `parallel` or `race`):**
   - Compute deterministic `scope_id = BLAKE3("GIFT:CPS:SCOPE:V1\0" || wf_id || parent_scope || site_id || iter)`.
   - In one `Db.Tx`: `INSERT INTO gift_cps_scopes ... ON CONFLICT DO NOTHING`; `INSERT INTO gift_cps_branches` for $i \in 0..k-1$ (plus `i = k, branch_kind = 'Timeout'` if `race` has `timeout(d)`, with `deadline_at = now() + d`) `ON CONFLICT DO NOTHING`; update `gift_cps_checkpoints` with `flags |= HAS_CONC_SCOPE_LEDGER`.
   - *Crash Invariance:* If the pod crashes immediately after `COMMIT` (or before `COMMIT`), re-entering `[E-SCOPE-FORK]` is a pure no-op on existing rows.

2. **`[E-BRANCH-COMMIT-STEP]` (Atomic Step + Compensation Registration):**
   - When branch $i$ commits a `Db.tx` step or receives `ACKED` from an `E2` outbox step that has an attached `compensate { act(args) }`, the runtime atomically in **one `Db.Tx`**:
     1. Commits the step result / `gift_idempotency` `CommittedOk` row (if `Db.tx(idempotency: k_orig)`),
     2. Inserts `gift_cps_compensations(scope_id, i, comp_step = m, comp_idem_key = k_comp, orig_idem_key = k_orig, status = 'Pending')`,
     3. Advances `gift_cps_branches.branch_pc` and `branch_locals_cbor`.
   - **Zero-Gap Coupling:** It is **impossible** for a branch side effect to be durably `Committed` without its corresponding `compensate` frame being durably persisted in the exact same ACID transaction!

3. **`[E-PAR-JOIN-OK]` (`parallel` Normal Completion):**
   - When $\forall i \in \{0..k-1\},\; \mathcal{B}[s, i].\text{state} = \texttt{Committed}$:
   - Atomically in one `Db.Tx`: set $\mathcal{S}[s].\text{state} \leftarrow \texttt{Completed}$; promote all branch compensation frames $\mathcal{K}[s, 0] \mathbin{++} \mathcal{K}[s, 1] \mathbin{++} \dots \mathbin{++} \mathcal{K}[s, k-1]$ in **strict lexical branch order** onto the parent scope's compensation stack (so if a *later* outer step fails, they unwind in exact reverse lexical order: branch $k-1$ LIFO, then $\dots$, then branch $0$ LIFO); resume parent continuation with tuple `(res_0, ..., res_{k-1})`.

4. **`[E-PAR-FAIL-ABORT]` (`parallel` Sibling Failure):**
   - When any branch $j$ transitions to `Failed(e)` (and $\mathcal{S}[s].\text{state} = \texttt{Running}$):
   - Atomically in one `Db.Tx`:
     - Set $\mathcal{S}[s].\text{state} \leftarrow \texttt{Compensating}$, $\mathcal{S}[s].\text{terminal\_err\_cbor} \leftarrow \text{GFCBOR1}(e)$.
     - For every sibling $i \neq j$ with $\mathcal{B}[s, i].\text{state} = \texttt{Running}$: set $\mathcal{B}[s, i].\text{state} \leftarrow \texttt{Cancelling}$.
     - For every branch $i$ (including $j$ itself if $j$ committed earlier steps before failing!) with $\mathcal{B}[s, i].\text{state} \in \{\texttt{Committed}, \texttt{Failed}\}$ and $|\mathcal{K}[s, i]| > 0$: set $\mathcal{B}[s, i].\text{state} \leftarrow \texttt{Compensating}$.
     - Atomically mark all `PENDING` outbox rows in $\mathcal{O}$ for `(s, i)` as `CANCELLED`.

5. **`[E-RACE-CAS-WIN]` (`race` Deterministic Winner Commitment):**
   - When branch $w$ completes (`Ok(v)` for value branch, or $\tau \ge \text{deadline\_at}$ for `timeout` branch $k$), execute the atomic Postgres CAS (§4.1):
     `UPDATE gift_cps_scopes SET winner_branch_idx = $w, scope_state = 'DrainingLosers' WHERE ... AND winner_branch_idx IS NULL AND fence_token = $fence`.
   - **If 1 row updated (Won CAS):**
     - Set $\mathcal{B}[s, w].\text{state} \leftarrow \texttt{Committed}$ (or `Failed(timeout_err)` if timeout branch fails).
     - For every losing branch $j \neq w$: transition `Running -> Cancelling` (and `Committed -> Compensating` if a concurrent branch had already committed locally before losing CAS), and atomically mark all `PENDING` outbox rows of branch $j$ as `CANCELLED`.
   - **If 0 rows updated (Lost CAS):**
     - Another branch $w' \neq w$ already committed `winner_branch_idx = w'`. Branch $w$ immediately transitions to `Compensating` (if $|\mathcal{K}[s, w]| > 0$ or $w$ just committed a side effect) or `Cancelled` (if zero side effects).

6. **`[E-DRAIN-DISPATCHING]` (Mandatory In-Flight `E2` Fence & Reconciliation for `Cancelling` Branches):**
   - A `Cancelling` branch $j$ with any `DISPATCHING` outbox row $o \in \mathcal{O}$ **cannot** transition to `Cancelled` until every such $o$ is resolved:
     - **`IdempotentE2`:** Increment `o.fence_token` (fencing any zombie dispatcher), query or await deterministic completion/cancellation. If external side effect is confirmed absent -> mark `o.status = 'CANCELLED'`. If confirmed committed -> record its `compensate` frame in $\mathcal{K}[s, j]$ and transition branch $j$ to `Compensating`.
     - **`ReconcilableE2`:** Invoke `reconcile(o.client_ref)`. If `NotFound` -> mark `o.status = 'CANCELLED'`. If `Found(handle)` -> push `compensate(handle)` onto $\mathcal{K}[s, j]$ and transition branch $j$ to `Compensating`.
     - **`OpaqueNonIdempotentE2`:** Cannot determine whether the external HTTP call landed! Transition $o$ to `AMBIGUOUS_HALT`, branch $j$ to `Halted`, and scope $s$ to `Halted` (**Law R8**).
   - Once all child scopes of $j$ are terminal and all `DISPATCHING` rows of $j$ are resolved: if $|\mathcal{K}[s, j]| = 0$, set $\mathcal{B}[s, j].\text{state} \leftarrow \texttt{Cancelled}$; else set $\mathcal{B}[s, j].\text{state} \leftarrow \texttt{Compensating}$.

7. **`[E-COMP-LIFO-STEP]` (Crash-Idempotent Reverse LIFO Compensation Step):**
   - For a branch $j$ in `Compensating`: select the **maximum** `comp_step = r` in `gift_cps_compensations` where `status IN ('Pending', 'Dispatching')`.
   - Mark `status = 'Dispatching', attempt_count += 1, fence_token = \phi` in Postgres **before** any external I/O.
   - Execute `CompensateRegistry[epoch_id][action_id](args_cbor, idempotency_key = k_comp)`:
     - If `orig_idem_key` is present (`Db.tx(idempotency:)` frame), execute the compensating SQL mutation **and** the Doc `58` §2.4 atomic `CommittedOk -> Compensated` tombstone (`comp_key = k_comp`) in the **same** SQL transaction, alongside `UPDATE gift_cps_compensations SET status = 'Compensated'`.
     - Otherwise (external `IdempotentE2` compensator), pass `Idempotency-Key: <k_comp>` to the remote endpoint; upon `Ok` (or idempotent `AlreadyCompensated`), commit `UPDATE gift_cps_compensations SET status = 'Compensated'`.
   - When zero uncompensated rows remain for `(s, j)`, set $\mathcal{B}[s, j].\text{state} \leftarrow \texttt{Compensated}$.

8. **`[E-SCOPE-EXIT]` (Barrier Completion):**
   - **For `Race` in `DrainingLosers`:** Once $\forall j \neq w,\; \mathcal{B}[s, j].\text{state} \in \{\texttt{Cancelled}, \texttt{Compensated}\}$:
     - Promote **only** the winner's compensation stack $\mathcal{K}[s, w]$ onto the parent scope's stack; set $\mathcal{S}[s].\text{state} \leftarrow \texttt{Completed}$; resume parent with $\mathcal{B}[s, w].\text{result\_cbor}$.
   - **For `Parallel` in `Compensating`:** Once $\forall i \in \{0..k-1\},\; \mathcal{B}[s, i].\text{state} \in \{\texttt{Cancelled}, \texttt{Compensated}\}$ (with zero `Running`/`Cancelling`/`Compensating` rows):
     - Set $\mathcal{S}[s].\text{state} \leftarrow \texttt{FailedCompensated}$; propagate `Fail(terminal_err_cbor)` to the parent scope (triggering the parent's own LIFO unwind!).

9. **`[E-CRASH]` & `[E-RECOVER]` (Arbitrary Crash & Lease-Fenced Recovery):**
   - **`[E-CRASH]`:** At *any* point between SQL transactions (or mid-HTTP call), the worker process terminates; all in-memory state is lost; uncommitted Postgres transactions roll back automatically.
   - **`[E-RECOVER]`:** After `lease_expires_at < now()`, a healthy worker claims the workflow via atomic `UPDATE gift_cps_checkpoints SET status = 'Running', fence_token = fence_token + 1, lease_owner = $me, lease_expires_at = now() + $lease_dur WHERE ... RETURNING fence_token, gsp2_frame`.
   - Worker runs the Doc `58` §1.4 5-Step Resume Decode Gate, propagates the new `fence_token = \phi'` into active `gift_cps_scopes` / `gift_cps_branches`, and deterministically dispatches based on `scope_state`:
     - `Running` -> reconcile any `DISPATCHING` outbox rows first, then resume only branches with `state = 'Running'` in fixed lexical order `0..k-1`.
     - `DrainingLosers` -> resume draining/compensating only losing branches $j \neq w$ not yet in `{Cancelled, Compensated}`.
     - `Compensating` -> resume draining/compensating all branches not yet in `{Cancelled, Compensated}` in strict descending `(branch_idx DESC, comp_step DESC)` order.
     - `Completed` / `FailedCompensated` -> skip scope immediately and resume parent continuation with persisted result/error.
     - `Halted` -> do nothing; remain parked for `gift ops resolve-halt`.

---

## 4. Formal Soundness Theorems & Exact SQL Protocols

### 4.1 Theorem 1: Deterministic Winner Commitment (`race` Single-Winner Safety & Mandatory Loser Drain)

#### Exact Atomic Winner-CAS SQL (`SqlxAdapter`)

```sql
-- Executed inside a single fenced Db.Tx when branch $branch_idx completes in race scope $scope_id:
WITH claim_winner AS (
  UPDATE gift_cps_scopes
     SET winner_branch_idx = $4,               -- branch_idx (0..k-1 or k for timeout)
         scope_state       = 'DrainingLosers',
         updated_at        = now()
   WHERE tenant_id         = $1
     AND workflow_id       = $2
     AND scope_id          = $3
     AND scope_kind        = 'Race'
     AND scope_state       = 'Running'
     AND winner_branch_idx IS NULL
     AND fence_token       = $5                -- Monotonic lease fence (defeats zombies)
  RETURNING winner_branch_idx
),
mark_winner_branch AS (
  UPDATE gift_cps_branches
     SET state       = 'Committed',
         result_cbor = $6,
         updated_at  = now()
   WHERE tenant_id   = $1
     AND workflow_id = $2
     AND scope_id    = $3
     AND branch_idx  = $4
     AND EXISTS (SELECT 1 FROM claim_winner)
),
cancel_losing_branches AS (
  UPDATE gift_cps_branches
     SET state      = CASE
                        WHEN state = 'Running'   THEN 'Cancelling'
                        WHEN state = 'Committed' THEN 'Compensating'
                        ELSE state
                      END,
         updated_at = now()
   WHERE tenant_id   = $1
     AND workflow_id = $2
     AND scope_id    = $3
     AND branch_idx <> $4
     AND EXISTS (SELECT 1 FROM claim_winner)
),
abort_pending_loser_outbox AS (
  UPDATE gift_outbox
     SET status     = 'CANCELLED',
         updated_at = now()
   WHERE tenant_id   = $1
     AND workflow_id = $2
     AND scope_id    = $3
     AND branch_idx <> $4
     AND status      = 'PENDING'
     AND EXISTS (SELECT 1 FROM claim_winner)
)
SELECT winner_branch_idx FROM claim_winner;
```

#### Proof of Theorem 1 (Single-Winner Safety, Crash Stability & Loser Drain Completeness)

1. **Single-Winner Mutual Exclusion:** `gift_cps_scopes` has primary key `(tenant_id, workflow_id, scope_id)`. PostgreSQL row-level `UPDATE` acquires an exclusive row lock (`FOR NO KEY UPDATE`) on the scope row and evaluates `WHERE winner_branch_idx IS NULL AND fence_token = $5` under Read Committed re-evaluation semantics. Therefore, even if two branches (or a branch and a `timeout` worker) attempt to commit simultaneously, **at most one** transaction observes `winner_branch_idx IS NULL` and commits `winner_branch_idx = w`. All other attempts return 0 rows and enter the loser path.
2. **Zombie-Worker Immunity:** Any partitioned worker holding an expired lease has $\phi_{\text{zombie}} < \phi_{\text{active}}$. Its `WHERE fence_token = $5` predicate evaluates to `false`, affecting 0 rows and aborting with `Cancel(wf_id, .LeaseLost)`.
3. **Crash Stability (Pre-CAS vs. Post-CAS):**
   - *Crash before `COMMIT` of `claim_winner`:* PostgreSQL rolls back `claim_winner`; `winner_branch_idx` remains `NULL`. On recovery, `[E-RECOVER]` reconciles any `DISPATCHING` outbox row of branch $w$ before resuming the race: if $w$'s external call actually succeeded, $w$ enters `Committed` without re-issuing the call and immediately attempts `claim_winner`; if another branch $w'$ won in the meantime, $w$'s discovered side effect is compensated.
   - *Crash after `COMMIT` of `claim_winner`:* `winner_branch_idx = w` and `scope_state = 'DrainingLosers'` are durable. Because no rule ever overwrites a non-null `winner_branch_idx`, recovery deterministically preserves winner $w$ and resumes draining losers $j \neq w$.
4. **Mandatory Loser Drain & Zero Orphan Side Effects:** By `[E-SCOPE-EXIT]`, `scope_state` cannot transition from `DrainingLosers` to `Completed` until $\forall j \neq w,\; \mathcal{B}[s, j].\text{state} \in \{\texttt{Cancelled}, \texttt{Compensated}\}$. Every losing branch's `PENDING` outbox rows are atomically `CANCELLED` in the same TX as `claim_winner`, every `DISPATCHING` row is reconciled by `[E-DRAIN-DISPATCHING]`, and every committed step in $\mathcal{K}[s, j]$ is unwound in strict reverse LIFO order by `[E-COMP-LIFO-STEP]`. Thus, when `race` returns `v_w`, **zero** losing branches have uncompensated committed side effects or orphaned background tasks. $\blacksquare$

---

### 4.2 Theorem 2: Crash-Idempotent Compensation Replay (At-Least-Once Execution / Effectively-Once Semantic Effect)

#### Static Compile-Time Prerequisite (`P3.0` Enforcement)

Crash-idempotent replay is **unsound** if a user-authored `compensate { ... }` block invokes a non-idempotent external effect. Gift v1.0 prevents this **statically at compile time** in `gift-check` (`P3.0`, Doc `17` Namespace 7):
- **`E-REC-COMPENSATE-NON-IDEMPOTENT`**: Every effect invoked inside `compensate { ... }` MUST have idempotency lattice rank $\le \text{Idempotent}$ (`Pure`, `ReadOnly`, or `IdempotentE2` accepting `Idempotency-Key`, or local `Db.tx` mutations). Invoking `ReconcilableE2` or `OpaqueNonIdempotentE2` inside `compensate` is a **hard compile error**.
- **`E-REC-COMPENSATE-IN-TX`**: Registering `compensate { ... }` lexically inside `with Db.tx(...)` is a **hard compile error** (prevents double-undo from SQL `ROLLBACK` + Saga unwind).
- **`E-REC-COMPENSATE-EXCEEDS-BUDGET`**: Static compensation stack depth exceeding `[limits.durable].max_compensate_frames` (or unbounded loops registering `compensate` without a bounded `for` / `parallel(limit: N)`) is a **hard compile error**.

#### Exact Deterministic LIFO Resume & Idempotency Key Protocol

On initial unwind or after any crash during `Compensating`, the worker queries the next uncompensated entry in strict reverse LIFO order:

```sql
-- 1. Select highest uncompensated LIFO entry for branch (scope_id, branch_idx):
SELECT comp_step, comp_idem_key, epoch_id, action_id, orig_idem_key, args_cbor, status
  FROM gift_cps_compensations
 WHERE tenant_id   = $1
   AND workflow_id = $2
   AND scope_id    = $3
   AND branch_idx  = $4
   AND status IN ('Pending', 'Dispatching')
 ORDER BY comp_step DESC
 LIMIT 1
 FOR UPDATE;

-- 2. Mark 'Dispatching' with active fence_token BEFORE any external I/O:
UPDATE gift_cps_compensations
   SET status        = 'Dispatching',
       attempt_count = attempt_count + 1,
       fence_token   = $5,
       updated_at    = now()
 WHERE tenant_id   = $1 AND workflow_id = $2
   AND scope_id    = $3 AND branch_idx  = $4
   AND comp_step   = $6;

-- 3. After IdempotentE2 ack (with header Idempotency-Key: <comp_idem_key>)
--    OR inside the same Db.tx as local undo + Doc 58 §2.4 CommittedOk -> Compensated tombstone:
UPDATE gift_cps_compensations
   SET status     = 'Compensated',
       updated_at = now()
 WHERE tenant_id   = $1 AND workflow_id = $2
   AND scope_id    = $3 AND branch_idx  = $4
   AND comp_step   = $6
   AND fence_token = $5;
```

#### Proof of Theorem 2 (Inductive Crash-Idempotent LIFO Unwind)

Let a branch $(s, j)$ have $m \ge 1$ committed compensation frames $[c_0, c_1, \dots, c_{m-1}]$, and let the workflow experience $C \ge 0$ arbitrary pod crashes during compensation. We prove by induction on $(r, C)$ where $r \in \{m-1, \dots, 0\}$ is the highest `comp_step` with `status != 'Compensated'`:

1. **Strict Reverse LIFO Ordering:** The SQL query selects strictly `MAX(comp_step)` among uncompensated rows, and `[E-COMP-LIFO-STEP]` never advances to $r - 1$ until step $r$ commits `status = 'Compensated'`. Therefore, for all $0 \le a < b \le m - 1$, $c_b$ completes before $c_a$ is ever marked `Dispatching`.
2. **At-Least-Once Execution Across Arbitrary Crashes:**
   - If a crash occurs *before* `status = 'Dispatching'` commits: step $r$ remains `Pending`; on restart, `[E-RECOVER]` selects step $r$ again.
   - If a crash occurs *after* `status = 'Dispatching'` commits and *before* `status = 'Compensated'` commits: step $r$ remains `Dispatching`; on restart, `[E-RECOVER]` selects `status IN ('Pending', 'Dispatching')`, so step $r$ is re-executed.
   - Because $r$ strictly decreases only upon durable `COMMIT` of `status = 'Compensated'`, no committed compensation frame can ever be skipped.
3. **Effectively-Once Semantic Effect:**
   - Every invocation of step $r$ across all crash retries uses the **exact same** deterministic key:
     $$k_{\text{comp}}(s, j, r) = \text{BLAKE3}\!\big(\texttt{"GIFT:CPS:COMP:KEY:V1\textbackslash 0"} \,\|\, \text{workflow\_id} \,\|\, s \,\|\, \text{le16}(j) \,\|\, \text{le32}(r)\big)$$
   - For local `Db.tx` compensations: the undo mutation, the Doc `58` §2.4 `gift_idempotency` tombstone (`CommittedOk -> Compensated`), and `gift_cps_compensations.status = 'Compensated'` commit atomically in **one** SQL transaction — so a crash either rolls back all three or commits all three (exact-once).
   - For external `E2` compensations: static rule `E-REC-COMPENSATE-NON-IDEMPOTENT` guarantees the target effect satisfies the idempotency law $\text{exec}(k_{\text{comp}}, \text{exec}(k_{\text{comp}}, \sigma)) \equiv \text{exec}(k_{\text{comp}}, \sigma)$. Therefore, $n \ge 1$ crash-induced retries with identical $k_{\text{comp}}$ produce an **effectively-once** external state transition.
4. **Epoch-Pinned Compensation Continuity (Axiom A2):** Because each `gift_cps_compensations` row carries its creation `epoch_id` and self-contained `args_cbor`, a crash followed by a rolling deployment from epoch $N$ to $N+1$ still unwinds step $r$ via the retained `CompensateRegistry[N][action_id]` without breaking schema compatibility. $\blacksquare$

---

## 5. Theorem 3: 100% Bit-Exact Parity with `SimRuntime` DST (Exhaustive Yield-Point Crash Injection)

Gift v1.0 rejects "works on my laptop, fails in production" concurrency testing. Every rule in §§2–4 is executed identically by **`SimRuntime` + `MemDb`** during `gift test --dst` and recorded into `GFTREC01` (`*.gftr`) traces.

### 5.1 Deterministic Scheduling & `MemDb` Parity Contract

1. **Zero `tokio::select!` Randomness:** Both production `gift-runtime` and `SimRuntime` poll branches in **fixed lexical order** `(0, 1, ..., k-1, k_timeout)`.
2. **Locked `EventPQ` Priority Order:** `SimRuntime` drives all events from a single-threaded deterministic priority queue keyed by `(virtual_time, priority, node_id, seq_no)` with locked priorities:
   $$\texttt{P\_CANCEL}(0) < \texttt{P\_COMPLETION}(1) < \texttt{P\_TIMER}(2) < \texttt{P\_SPAWN}(3) < \texttt{P\_POOL\_WAKE}(4)$$
   At exact deadline equality `virtual_time == deadline_at`, `P_COMPLETION(1) < P_TIMER(2)` ensures a completing value branch deterministically beats `timeout(d)`.
3. **Exact `MemDb` SQL Semantics:** `MemDb` implements the exact primary keys, `CHECK` constraints, `winner_branch_idx IS NULL` CAS, `fence_token` guards, `CommittedOk -> Compensated` tombstones, and canonical lock-order cycle detector of §§2.3–2.4.
4. **Byte-Exact `CausalHash` Folding:** Every branch state transition, winner CAS, outbox `DISPATCHING`/`CANCELLED`/`ACKED` transition, and compensation step folds into the RFC 8949 CDE `GFCBOR1` + `BLAKE3` `CausalHash` chain, guaranteeing bit-exact cross-architecture (`x86_64` / `aarch64`) replay from a single 64-bit seed.

### 5.2 Exhaustive Yield-Point Crash Injection Matrix (`YP-01` .. `YP-12`)

`SimRuntime` exposes a systematic fault injector `Chaos.crash_at(yp)` that injects a `SIGKILL` (dropping all in-memory pod state, expiring the lease, and spawning a fresh recovery pod with `fence_token + 1`) at **every single atomic yield boundary** in `parallel`, `race`, and `compensate`:

| Yield Point | Exact Crash Injection Boundary | Expected Recovery Behavior (`[E-RECOVER]`) | Verified Invariant |
| :--- | :--- | :--- | :--- |
| **`YP-01`** | After `scope_id` computed, *before* `gift_cps_scopes` `COMMIT` | Scope re-forked cleanly with identical deterministic `scope_id` | Zero duplicate scopes |
| **`YP-02`** | After `gift_cps_scopes` `COMMIT`, *before* parent `GSP2` update | `ON CONFLICT DO NOTHING` attaches to existing scope + branches | Idempotent fork |
| **`YP-03`** | `parallel`: after `branch_a` commits `Db.tx` + `comp_a`, while `branch_b` is `Running` | `branch_a` skipped (`Committed`); only `branch_b` resumes | Zero double-charge on `branch_a` |
| **`YP-04`** | `parallel`: after `branch_b` records `Failed`, *before* `branch_a` starts `Compensating` | Recovery sees `scope_state = 'Compensating'`, unwinds `branch_a` LIFO | Guaranteed sibling unwind |
| **`YP-05`** | `race`: after `provider_a` sends HTTP (`DISPATCHING`), *before* HTTP response arrives | Recovery reconciles `provider_a` (`reconcile`/idempotency) before race resumes | Zero phantom/duplicate external call |
| **`YP-06`** | `race`: after `provider_a` receives HTTP `200 OK`, *before* `scope_winner` CAS `COMMIT` | Recovery reconciles `provider_a` -> `Committed`; either wins CAS or compensates if `provider_b`/`timeout` won | Theorem 1 Crash Stability |
| **`YP-07`** | `race`: after `scope_winner = 0` CAS `COMMIT`, while loser `provider_b` has `PENDING` outbox | `PENDING` outbox was atomically `CANCELLED` in CAS TX; `provider_b` immediately `Cancelled` | Zero wasted loser dispatch |
| **`YP-08`** | `race`: after `scope_winner = 0` CAS `COMMIT`, while loser `provider_b` has `DISPATCHING` HTTP | Recovery stays in `DrainingLosers`, fences & reconciles `provider_b`; if landed, runs `void_lock(b)` | Zero orphaned loser commitment |
| **`YP-09`** | `race`: across `timeout(5s)` deadline (`pod dead for 10s`) | Persisted absolute `deadline_at` fires immediately on recovery if `winner_branch_idx IS NULL` | Deterministic deadline preservation |
| **`YP-10`** | `compensate`: after `comp_step = r` marked `Dispatching`, *before* external refund HTTP | Recovery re-runs step `r` with identical `k_comp` | Theorem 2 At-Least-Once |
| **`YP-11`** | `compensate`: after external refund HTTP `200 OK`, *before* `status = 'Compensated'` `COMMIT` | Recovery replays step `r` with identical `k_comp` -> idempotent `AlreadyRefunded` -> `Compensated` | Theorem 2 Effectively-Once |
| **`YP-12`** | `compensate`: after `comp_step = 1` `Compensated`, *before* `comp_step = 0` starts | Recovery resumes strictly at `comp_step = 0` (never re-runs `comp_step = 1`) | Strict reverse LIFO resumption |

### 5.3 Bisimulation Proof Sketch ($\mathcal{M}_{\text{PG}} \approx_{\text{obs}} \mathcal{M}_{\text{Sim}}$)

Let $\mathcal{M}_{\text{PG}}$ be the production PostgreSQL + `gift-runtime` transition system and $\mathcal{M}_{\text{Sim}}$ be the `MemDb` + `SimRuntime` transition system. Define the observation equivalence relation $\sim$ over configurations by equality of `(gift_cps_scopes, gift_cps_branches, gift_cps_compensations, gift_outbox, gift_idempotency, external_idempotent_state)` modulo wall-clock timestamps `created_at`/`updated_at`.
1. **Forward Simulation:** Every production SQL transaction in §§3–4 executes the exact same compiled state-machine step and lock-ordered SQL contract as `MemDb`. Every production pod crash maps to a `[E-CRASH]` event at one of the 12 yield points `YP-01..YP-12` (the only points where durable state or external I/O boundaries change).
2. **Backward Simulation:** Every `SimRuntime` trace with injected crashes at `YP-01..YP-12` and network delays/reordering corresponds to a realizable asynchronous execution of $\mathcal{M}_{\text{PG}}$.
3. **Consequence:** Any safety violation (double winner, skipped compensation, uncompensated loser HTTP call, or deadlock) reachable in production $\mathcal{M}_{\text{PG}}$ is reachable and deterministically reproducible in $\mathcal{M}_{\text{Sim}}$ via `gift test --dst --seed <S>` and replayable step-by-step via `gift replay <trace.gftr>`. $\blacksquare$

---

## 6. Complete Gift v1.0 End-to-End Example & Executable DST `spec`

```gift
use std.durable.{Durable, timeout}
use std.money.{Money, Usd}
use std.time.{secs}

type CheckoutErr =
  | PaymentDeclined(reason: Text)
  | OutOfStock(sku: SkuId)
  | FxQuoteTimedOut
  | ProviderUnavailable

export fn checkout_with_fx(
  order_id: OrderId,
  sku: SkuId,
  amount: Money<Usd>,
  fx_req: FxReq
) -> Receipt ! CheckoutErr with Durable + Db + Payment + Inventory + FxProviderA + FxProviderB + Clock {
  // 1. Race two FX providers against a durable 5-second deadline.
  //    If Provider B already sent an HTTP lock before Provider A wins the Postgres CAS,
  //    DrainingLosers reconciles Provider B and runs void_lock(lock_b) before returning!
  let fx_lock = race {
    let a = FxProviderA.lock_rate(fx_req)?
      compensate { FxProviderA.void_lock(a) }
    a
  ,
    let b = FxProviderB.lock_rate(fx_req)?
      compensate { FxProviderB.void_lock(b) }
    b
  ,
    timeout(5.secs()) => fail .FxQuoteTimedOut
  }

  // 2. Execute payment capture and inventory reservation in parallel.
  //    If Inventory.reserve fails (or pod crashes mid-flight), Payment.refund(c)
  //    and the outer fx_lock compensation unwind in strict reverse LIFO order!
  let (charge_id, hold_id) = parallel {
    let c = Payment.charge(order_id, amount, fx_lock.rate)?
      compensate { Payment.refund(c) }
    c
  ,
    let h = Inventory.reserve(order_id, sku)?
      compensate { Inventory.release(h) }
    h
  }

  Receipt.new(order_id, fx_lock.id, charge_id, hold_id)
}

spec checkout_with_fx {
  // Exhaustive yield-point crash-injection DST (YP-01..YP-12):
  simulate "crash at every yield point preserves single FX lock and zero uncompensated charges"
    with Chaos(crash_every_yield: true, network_partition_prob: 0.15, seeds: 10_000) {
    let outcome = checkout_with_fx(order_id, sku, amount, fx_req)
    match outcome {
      Ok(r) => {
        must FxProviderA.active_locks(fx_req) + FxProviderB.active_locks(fx_req) == 1
        must Payment.net_charged(order_id) == amount
        must Inventory.active_holds(order_id) == 1
      }
      Fail(_) => {
        must FxProviderA.active_locks(fx_req) == 0
        must FxProviderB.active_locks(fx_req) == 0
        must Payment.net_charged(order_id) == Money<Usd>.zero()
        must Inventory.active_holds(order_id) == 0
      }
    }
  } by dst(seeds: 10_000)
}
```

---

## 7. `gift.toml [limits.durable]` Class 2 Budgets & Honest Residual Risk Ledger

### 7.1 Class 2 Operational Budgets (Zero Hardcoded Magic Numbers — Law 9)

```toml
[limits.durable]
# Inherited from Doc 58:
warn_cps_frame_bytes      = 65_536
max_cps_frame_bytes       = 262_144
lease_duration_secs       = 30

# Added by Lock A6b (PersistedCps x parallel/race/compensate):
max_parallel_branches     = 64        # Static bound checked by P3.0 for parallel/race fanout
max_scope_nesting_depth   = 8         # Max nested parallel/race depth inside PersistedCps
max_compensate_frames     = 128       # Static ceiling enforced by E-REC-COMPENSATE-EXCEEDS-BUDGET
loser_drain_timeout_secs  = 300       # Escalates stuck loser drain to operator alert / Halt
comp_retry_initial_ms     = 250       # Exponential backoff base for transient IdempotentE2 comp retries
comp_retry_max_ms         = 30_000    # Backoff cap for compensation replay
```

### 7.2 Honest Residual Risk Ledger (Constitution Law 11 — CAP/FLP/Two-Generals Boundary)

| Boundary Condition | Why It Is Mathematically Irreducible | Gift v1.0 Fail-Closed Mitigation |
| :--- | :--- | :--- |
| **1. `OpaqueNonIdempotentE2` Crash in `DISPATCHING`** | By the Two Generals Problem, if a remote API accepts neither `Idempotency-Key` nor a `reconcile(client_ref)` query, no client can distinguish a lost request from a lost response after a crash. | Statically banned inside `compensate { ... }` (`E-REC-COMPENSATE-NON-IDEMPOTENT`). In forward `parallel`/`race` branches, crash during `DISPATCHING` halts fail-closed into `AMBIGUOUS_HALT` (`Halted`, Law R8) for operator reconciliation — never silent double-execution or silent leak. |
| **2. Permanently Unavailable Remote Compensator** | If an external payment/FX provider suffers a multi-day outage during `Compensating`, local code cannot force remote side effects to undo. | `gift_cps_compensations` persists indefinitely in `Dispatching` with exponential backoff + Prometheus/OTLP alerting; workflow never falsely reports `FailedCompensated` until remote `200 OK` is received. |
| **3. Non-Compliant Remote `Idempotency-Key` Implementation** | Gift proves idempotency assuming the remote `IdempotentE2` provider honors `Idempotency-Key` for at least `idempotency_ttl_secs`. If a third-party server ignores the header, duplicates can occur. | Enforced via contract tests + `std.reconcile` scheduled ledger drift audits comparing `gift_cps_compensations` against provider settlement feeds. |
