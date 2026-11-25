# 18. Gift v1.0 — Second-Round Hostile Cross-Feature Meta-Coherence Audit

> **Audit Scope:** Cross-feature interaction stress test between **Milestone 32** (Typestate `states`, `|>` `RelPlan`, `P3.75 const` + `std.reflect`, Rank-2 `'t` `Session<Role> + Tenant`, 8-Law Recovery Algebra, `Db.tx(idempotency:)`, `Money<C>`, Extended `FOLLOW_TYPE_ARGS`, Call-Site `var`, Hoare Evidence Lattice, Zero-Column-Alignment `gift fmt`) and the **M1–M30 Foundation** (`PersistedCps<S>`, `GSP2`, `core_m0`, MVS-2A, Mode 3 `Secret<T>`/`StaleView<T>`, Wall 2 `GFC1 v2`, Affine `Cont`, LL(1) Grammar).
>
> **Hard Constraints Verified Across All 8 Locks:** **+0 Global Reserved Keywords** (frozen at 30: 28 syntax + `true`/`false`), **+0 `@` Attributes**, **+0 LOC Wall 2 (`gift-verifier`) TCB**, **0 `unsafe` in Zone A/B**.

---

## Executive Audit Scorecard

| # | Cross-Feature Collision Zone | Severity Found | Root Failure Mode | Surgical Lock IDs | New Keywords / Wall 2 LOC |
| :---: | :--- | :--- | :--- | :--- | :---: |
| **1** | Typestate `Order<Paid>` × `PersistedCps<S>` × `states` Evolution | **CRITICAL** | Stale typestate handle across durable yield resurrects a `Refunded` row into `Shipped` | `TS-CPS-1..3` | `+0` / `+0` |
| **2** | `P3.75 const` + `std.reflect` × `opaque type` × `Secret<T>` × `Money<C>` | **HIGH** | `opaque type` blocks `Money<Usd>` scale OR `fields_of<Container<Secret<T>>>` leaks inner secret type/size | `REF-OPAQUE-1`, `REF-SECRET-2` | `+0` / `+0` |
| **3** | Rank-2 `'t` (`Session + Tenant`) × `|>` `RelPlan` × `parallel`/`race` × `DurableLease` | **CRITICAL** | Brand escape via `parallel`/`impersonate`, stale-tenant `RelPlan` execution, unverified `'t` re-branding on `GSP2` resume | `TEN-PAR-1`, `TEN-REL-2`, `TEN-CPS-3` | `+0` / `+0` |
| **4** | `Db.tx(idempotency:)` × 8-Law Recovery × `compensate` × Affine `Cont` | **CRITICAL** | Post-commit `fail` + `compensate` leaves `CommittedOk` in `gift_idempotency` -> retry replays stale `Ok` (**Free-Money Exploit**) | `IDEMP-1..3` | `+0` / `+0` |
| **5** | Extended `FOLLOW_TYPE_ARGS` × Call-Site `var` × `while true` × Contextual Keywords | **HIGH** | `bar(a < Mode.Fast, Mode.Slow > -1)` misparses as `<T, U> - 1`; `var` as unary op allows `f(var (a + b))` | `G-LT-1`, `G-VAR-2`, `G-WHILE-3`, `G-CTX-4` | `+0` / `+0` |
| **6** | Hoare Evidence Lattice (`Proven > Dst > Trust`) × `P2.5` Reachability × `by trust` Expiry | **HIGH** | Intra-design `by trust` helper/guard leaks into `conserves ... by smt`; `UNSAT` guard hides dead state from `P2.5` | `EV-1..3` | `+0` / `+0` |
| **7** | `Money<C: Currency>` × `Decimal<S>` × FX Conversion | **MEDIUM** | Raw `Decimal<2>` escape mixes USD/EUR; multi-currency FX rounding dust breaks `conserves` | `FX-1..3` | `+0` / `+0` |
| **8** | Zero-Column-Alignment `gift fmt` (`F1`–`F10`) × `states { ... }` × `|>` Multi-Line Pipelines | **MEDIUM** | Underspecified wrapping for `states`, `on ... from ... -> ...`, and `|>` pipelines causes formatter drift | `F2.b`, `F9.b`, `F10.b`, `F10.c` | `+0` / `+0` |

---

## 1. Typestate `Order<Paid>` × `PersistedCps<S>` Suspend/Resume × `states` Evolution

### Attack Scenarios

**Attack 1A — Zombie Resurrection Across Durable Yield:**
```gift
fn fulfill_order(id: OrderId, carrier: Carrier) with Db + Shipping + Durable -> TrackingId ! OrderErr {
  let order: Order<Paid> = Order.load<Paid>(id)?     // Snapshot at version = 3, state = Paid
  let label = Shipping.reserve_label(order.id)?      // <--- DURABLE CPS YIELD (GSP2 checkpoint!)
  // While suspended (e.g., 2 minutes), customer support executes `order.refund()` in Postgres:
  //   Postgres row is now: state_tag = Refunded, version = 4.
  // Workflow resumes. Local `order` STILL has static type `Order<Paid>`!
  order.ship(carrier, label)?                        // Calls `from Paid -> Shipped` on a Refunded order!
}
```
If `order.ship(...)` trusts the deserialized static type `Order<Paid>` and writes `state_tag = Shipped` to Postgres, a terminal `Refunded` order is illegally resurrected into `Shipped`, violating both the `states` transition DAG and financial conservation.

**Attack 1B — `states` Graph Evolution Across Live `GSP2` Checkpoints:**
A rolling deployment removes or splits state `Paid` into `Authorized -> Captured` while 10,000 workflows are parked in `GSP2` holding serialized `Order<Paid>` locals. Without a wire-level state tag contract, resuming those frames decodes corrupt `state_tag` values or violates `P2.5` reachability.

### Root Cause
Typestate `Order<S>` on a persistent `design Order in Db` conflates two distinct semantics:
1. A **point-in-time immutable value snapshot** (whose payload fields `paid_at`, `tx_id` were validly observed at `version = v`), and
2. A **live exclusive transactional witness** authorized to commit a transition `from Paid -> Shipped` in Postgres.

Inside `with Db.tx(...)` (`!CPS`), row-level `FOR UPDATE` locking makes both identical. Across a `PersistedCps<S>` yield, Postgres state is concurrently mutable by other actors, invalidating the live witness.

### Surgical Resolution Lock

* **Lock `TS-CPS-1` (Transactional Witness vs. Detached Snapshot Split):**
  - Inside `with Db.tx(...)` (`!CPS`), `Order.load<Paid>(id)?` emits `SELECT ... FOR UPDATE` with `state_tag = Paid`. Because `Db.tx` cannot suspend (`E-EFF-CPS-IN-NONCPS`), `Order<Paid>` is a **linearly valid live witness** for the entire transaction.
  - Every state-mutating `on` transition on a `design ... in Db` **MUST execute inside `with Db.tx(...)`** and lowers to an optimistic/locked SQL `UPDATE` predicate:
    ```sql
    UPDATE orders
       SET state_tag = $next_tag, version = version + 1, state_cbor = $next_cbor, updated_at = $now
     WHERE tenant_id = $ambient_tenant AND id = $id
       AND state_tag = ANY($allowed_from_tags) AND version = $expected_version
    RETURNING version;
    ```
    If `0` rows are updated, the adapter performs a deterministic read-back and returns `Fail(DbErr.StateConflict { expected_tags, actual_tag, expected_ver, actual_ver })` — never panicking or silently overwriting.

* **Lock `TS-CPS-2` (Automatic `StaleView` Decay Across CPS Suspension):**
  - Reusing M22/M24's existing `StaleView<T>` (zero new keywords), `gift-check`'s CPS live-variable pass automatically demotes any persistent `design` handle `D<S>` that is live across a CPS suspension point to **`StaleView<D<S>>`**.
  - **Allowed on `StaleView<Order<Paid>>`:** Reading immutable historical fields (`order.paid_at`, `order.tx_id`) for logging, metrics, or outbound idempotency keys.
  - **Forbidden on `StaleView<Order<Paid>>`:** Invoking any mutating `on` transition fails statically with **`E-STATE-STALE-ACROSS-YIELD`**.
  - **Canonical Recovery Pattern (Zero Boilerplate):** After resuming, the workflow enters `with Db.tx(...)` and calls either:
    1. `let live = Order.reload<Paid>(order.id)?` (re-locks the live row and narrows `state_tag == Paid`, returning `Fail(.StateChanged(actual))` if another actor moved it to `Refunded`), or
    2. `let live = Order.verify_version(order)?` (checks `version == order.version && state_tag == Paid` under `FOR UPDATE`).

* **Lock `TS-CPS-3` (`states` Evolution × Axiom A2 `GSP2` Contract):**
  - Every state node in `states { ... }` is assigned a permanent `SMALLINT` `state_tag` pinned in `schema.lock` (identical to Tier 3 `#N` tags). Deleting a state requires an explicit tombstone (`_ #tag` inside `states`), preventing tag reuse.
  - Adding a new state or outgoing edge is **Axiom A2 Tier I** (backward-compatible for parked `GSP2` frames).
  - Removing a state `S` or narrowing `S`'s payload fields while any workflow function references `Order<S>` across a yield fails `gift check --compat` with **`E-WIRE-STATE-EVOLUTION-BREAK`**, requiring either an Axiom A2 Tier II `handle SchemaLens` upcaster or workflow drain before removal.
  - `P2.5` reachability excludes tombstoned state tags from `E-STATE-DEAD-END` and verifies zero live `on` transitions target a tombstoned tag.

---

## 2. `P3.75 const` + `std.reflect` × `opaque type` × `Secret<T>` × `Money<C>`

### Attack Scenarios

**Attack 2A — `opaque type` vs. `Money<Usd>` Scale Inspection:**
`Money<C: Currency>` is declared `opaque type Money<C: Currency> = Decimal<C.SCALE>` so external code cannot forge amounts or strip currency tags. However, a `const fn` formatting buffer sizer or wire schema validator needs `Money<Usd>`'s decimal scale (`2`) or currency ISO code (`"USD"`). If `opaque type` blocks all `const` queries on `Money<Usd>`, `Money<C>` is unusable in `P3.75` metaprogramming; if `std.reflect` pierces `opaque type`, encapsulation breaks.

**Attack 2B — Generic Container `Secret<T>` Metadata & Size-Oracle Leakage:**
```gift
type Boxed<T> = { label: Str<32>, payload: T }
type ApiCreds = Boxed<Secret<Str<64>>>

const fn dump_schema<T>() -> Str<256> {
  // Attack 1: Inspect fields_of<ApiCreds>() to discover `payload` has type `Secret<Str<64>>`
  // Attack 2: Call `type_info<Secret<Str<64>>>().size_bytes` to leak fixed secret length `64`
  // Attack 3: Emit a Codec/Display serializer over `fields_of<ApiCreds>()` that reads `val.payload`
}
```
Even if `fields_of<Secret<T>>()` itself fails with `E-REFLECT-OPAQUE-TYPE`, reflecting on a **surrounding struct or generic container** `Boxed<Secret<Str<64>>>` can leak the inner type `Str<64>`, its byte length, or synthesize code that touches the secret field, violating Mode 3 TINI (`E-IFC-SECRET-LEAK`).

### Root Cause
1. No formal separation between **public `const` contract items** (associated `const`s / exported `const fn`s) and **private structural reflection** (`fields_of` / `variants_of` / `layout_of`).
2. `std.reflect` lacked a **recursive `contains_secret(T)` taint propagation rule** across composite and generic containers.

### Surgical Resolution Lock

* **Lock `REF-OPAQUE-1` (Public `const` Contract vs. Structural Reflection Firewall):**
  - `opaque type` blocks **ONLY structural representation queries** (`fields_of<T>()`, `variants_of<T>()`, `layout_of<T>()`) outside `T`'s defining module (`E-REFLECT-OPAQUE-TYPE`).
  - `opaque type` **PERMITS** reading exported associated `const` items and calling exported `const fn` methods defined by `T`'s module, plus nominal `type_info<T>().name` and `.is_opaque == true`.
  - Therefore, a `const fn` inspects `Money<Usd>` cleanly via `Usd.SCALE` (`2`), `Money<Usd>.scale()`, or `Usd.ISO_CODE` (`"USD"`) **without ever piercing `opaque type`**.

* **Lock `REF-SECRET-2` (Transitive `Secret<T>` Reflection & Size-Oracle Firewall):**
  - `Secret<T>` is `opaque type` in `std.crypto` (`fields_of<Secret<T>>()` -> `E-REFLECT-OPAQUE-TYPE`).
  - At `P3.75`, the compiler computes a recursive structural predicate `contains_secret(T) -> Bool` across all record fields, enum variant payloads, tuples, arrays, and generic instantiations.
  - When `fields_of<C>()` is invoked on any composite `C` (e.g., `ApiCreds = Boxed<Secret<Str<64>>>`):
    1. Every field `f` where `contains_secret(f.ty) == true` is returned with `f.is_secret == true` and **`f.ty_name == "<redacted:Secret>"`** — erasing the inner type `T` so `Str<64>` vs `Str<32>` vs `[U8; 32]` is never exposed.
    2. `f.size_bytes` on any `contains_secret` field or type is `None` (and calling `size_of<Secret<T>>()` or `size_of<ApiCreds>()` in `std.reflect` outside `std.crypto` fails statically with **`E-IFC-SECRET-SIZE-LEAK`** — preventing compile-time length-oracle side channels).
    3. `const for f in fields_of<C>()` may inspect `f.is_secret` **solely to skip or redact** the field. Any attempt to project, stringify, hash, or emit a `Codec`/`Display`/`MetricLabels` binding for a field with `f.is_secret == true` fails statically with **`E-IFC-SECRET-LEAK`**.
  - All `P3.75` reflection evaluates in air-gapped `gift-vm` Role 4 and erases completely before `P6`/`P8` (**+0 LOC Wall 2 TCB**).

---

## 3. Rank-2 Tenant Brand `'t` (`Session<Role> + Tenant`) × `|>` `RelPlan` Queries × `parallel`/`race` × `DurableLease`

### Attack Scenarios

**Attack 3A — Cross-Tenant Brand Escape via `parallel` / `race` + `Tenant.impersonate`:**
```gift
with Auth.authenticate(admin_req)? {   // Ambient brand `'t1`
  var leaked: Order? = None
  parallel {
    audit_current_tenant()
    with Tenant.impersonate(target_tenant, reason: "support #42") {  // Fresh brand `'t2`
      let other = Order.load(other_id)?                              // Branded `'t2`
      leaked = Some(other)                                           // Cross-tenant leak into `'t1`!
    }
  }
}
```

**Attack 3B — Stale-Tenant `RelPlan` Execution & Non-Postgres RLS Bypass:**
A query `let q = Order.query() |> filter(o => o.parent_id == my_order.id)` is built inside `'t1`, then passed into an impersonated block `'t2` and executed — or a pure fragment `Order.query() |> filter(o => o.total > 100.00)` is executed against DuckDB (`GFCAS2` Parquet) or Tantivy (Hybrid BM25+Vector), neither of which has Postgres `FORCE ROW LEVEL SECURITY`. If Tantivy filters `tenant_id` *after* top-K RRF fusion, tenant A's corpus frequencies and top-K cutoff leak tenant B's document presence.

**Attack 3C — Rank-2 `'t` Wire Erasure & Stale Role on `PersistedCps` Resume:**
Rank-2 brand `'t` is a zero-cost compile-time phantom erased before runtime. When a workflow suspends into `GSP2`, `'t` disappears on the wire. On resume 3 days later: (1) a buggy scheduler could dispatch the frame onto a worker scoped to tenant `'t2`, or (2) the initiating principal's role could have been downgraded from `BillingAdmin` to `Viewer` (or revoked) while parked.

### Root Cause
Rank-2 existential brand `'t` must be enforced consistently across three non-trivial boundaries: lexical concurrency forks (`parallel`/`race`), deferred query ASTs (`RelPlan`), and serialized continuations (`GSP2`).

### Surgical Resolution Lock

* **Lock `TEN-PAR-1` (`parallel`/`race` Brand Sharing & Strict Impersonation Non-Escape):**
  - Every arm of `parallel { ... }` and `race { ... }` inherits the **exact same ambient brand `'t`** from the enclosing scope (`Δ ⊢ arm_i : T_i with R_i` under `'t`).
  - `with Tenant.impersonate(target, reason: "...") { body }` introduces a fresh skolem `'t_imp` strictly scoped to `body`:
    1. Return type `R_out` must satisfy **`'t_imp ∉ fv(R_out)`** (`E-EFF-TENANT-BRAND-MISMATCH`).
    2. Outer `var` bindings from `'t_outer` are **unassignable with any value containing `'t_imp`** (and combined with MVS-2A `E-MVS-PARALLEL-VAR-RACE`, concurrent mutation of outer `var` in `parallel` is already statically banned).
    3. `with Tenant.impersonate(...)` requires `Session<SystemAdmin>` and synchronously appends an immutable `GFAUDIT1` entry (`actor, target_tenant, reason, span_id`) before executing `body`.

* **Lock `TEN-REL-2` (`RelPlan` Brand-Polymorphic Fragments & Mandatory 4-Backend RLS Injection):**
  - Pure composable fragments `Query<Row, B>` (capturing no `'t`-branded values) are **brand-polymorphic** and carry zero hardcoded `tenant_id`.
  - If a `RelPlan` captures a `'t1`-branded value (e.g., `my_order.id`), its type is inferred as `Query<'t1, Row, B>`. Executing it inside `'t2` fails statically with **`E-EFF-TENANT-BRAND-MISMATCH`**.
  - Terminal query execution (`.all()`, `.first()`, `.count()`, `.stream()`) requires `with Tenant` in its effect row, binds the **ambient `'t`** at execution time, and `P3.5` unconditionally compiles a mandatory tenant predicate into **all 4 backends**:
    1. **Postgres (`sqlx`/`sea-query`)**: `SET LOCAL app.tenant_id = $t` (`FORCE ROW LEVEL SECURITY`) **AND** explicit `WHERE tenant_id = $t` (defense-in-depth).
    2. **DuckDB / `GFCAS2` Parquet**: Mandatory partition/predicate pushdown `WHERE tenant_id = $t` + tenant-scoped CAS manifest prefix; returns `StaleView<Untrusted<Branded<'t, Row>>>`.
    3. **Tantivy / Hybrid BM25+Vector (`std.search`)**: Mandatory `BooleanQuery::Must(TermQuery(tenant_id == $t))` pushed into the index scorer **before** top-K & RRF fusion (never post-filtered), eliminating cross-tenant top-K/IDF leakage.
    4. **Zone A `BoundedFold`**: Operates strictly over an already-`'t`-branded `WorkingSet`.

* **Lock `TEN-CPS-3` (`GSP2` `CpsTenantHeader` & `DurableLease` Re-Branding Protocol):**
  - On suspension into `GSP2`, the runtime writes an authenticated `CpsTenantHeader`:
    `{ tenant_id: TenantId, principal_id: PrincipalId, role_tag: RoleTag, issued_at: WallTime, mac: BLAKE3_KEYED(k_cps, "GIFT:CPS:TENANT:V1\0" || workflow_id || tenant_id || principal_id || role_tag) }`.
  - On resume, **before** decoding user locals:
    1. Verify `mac` and assert `worker_tenant == header.tenant_id` (mismatch -> immediate **`Halt(TenantIsolationViolation)`** + `GFAUDIT1` security alert).
    2. Call `DurableLease<Role, Tenant>.reverify(header)` against live AuthZ/revocation state (e.g., SpiceDB `ZedToken` / OIDC revocation store). If the principal is revoked or downgraded below `Role`, resume transitions directly to **`Cancel(workflow_id, .LeaseRevoked)`**, unwinding existing `compensate` frames under a narrowly scoped `SystemCompensateCap<header.tenant_id>` without executing any forward step.
    3. Only after verification succeeds does the runtime open a fresh rank-2 existential scope `∃'t_resumed` and bind all restored `StaleView` frame locals to `'t_resumed`.

---

## 4. `with Db.tx(idempotency: key)` × 8-Law Recovery Algebra × `compensate` × Affine `Cont`

### Attack Scenarios

**Attack 4A — The Free-Money Exploit (`fail` After `Db.tx` Commits + `compensate` + Client Retry):**
```gift
fn checkout(cmd: CheckoutCmd) with Db + Shipping + Outbox -> OrderId ! CheckoutErr {
  let debit = with Db.tx(idempotency: cmd.key) {
    Account.debit(cmd.account_id, cmd.amount)?
  } compensate {
    with Db.tx(idempotency: cmd.key.derive("refund")) {
      Account.credit(cmd.account_id, cmd.amount)?
    }
  }
  // 1. Db.tx COMMITS -> `gift_idempotency` stores (cmd.key, req_hash, Ok(debit)).
  // 2. Shipping.book() FAILS -> `compensate` runs and REFUNDS the customer!
  // 3. Client retries `checkout(cmd)` with the SAME `cmd.key`!
  // 4. `Db.tx(idempotency: cmd.key)` hits `gift_idempotency`, sees cached `Ok(debit)`,
  //    SKIPS debiting the customer, and Shipping.book() now SUCCEEDS -> FREE MERCHANDISE!
  Shipping.book(debit)?
}
```

**Attack 4B — `Cancel` / `Halt` / Affine `Cont` Abort Inside `Db.tx`:**
1. If `let x = ... compensate { ... }` is registered *inside* `with Db.tx`, a subsequent `fail e` triggers BOTH Postgres `ROLLBACK` AND `Abort(Cont)`'s LIFO `compensate` unwind, double-undoing the operation!
2. If `Halt` strikes after Postgres commits `Db.tx` (during commit-ack return), what state is `gift_idempotency` in?

### Root Cause
1. `gift_idempotency` treated `CommittedOk` as permanently replayable, ignoring downstream Saga `compensate` invalidation.
2. `compensate` frames were not statically forbidden inside `!CPS Db.tx`, colliding with ACID `ROLLBACK` and Affine `Cont`'s LIFO `Abort(Cont)` finalizer.

### Surgical Resolution Lock

* **Lock `IDEMP-1` (`gift_idempotency` 4-State Lifecycle Aligned to the 4-Way Outcome Lattice):**
  Every row in `gift_idempotency` stores `(tenant_id, key, req_blake3, status, resp_cbor, created_at, expires_at)` with `status ∈ { CommittedOk, CommittedFail, Compensated, Halted }`:
  - **`Ok(v)` inside `Db.tx`**: Atomically inserts `status = CommittedOk, resp_cbor = GFCBOR1(v)` inside the **same** SQL transaction. Retries with matching `(key, req_blake3)` return cached `Ok(v)`; mismatched `req_blake3` returns `Fail(DbErr.IdempotencyPayloadMismatch)` (`HTTP 409`).
  - **`Fail(e)` inside `Db.tx`**: Default behavior is **full SQL `ROLLBACK`** (zero row written to `gift_idempotency`), allowing outer `Retry` (Law R2) to safely retry transient DB serialization failures. Only if opted into deterministic error caching (`Db.tx(idempotency: key, cache_err: true)`) does an autonomous reject-record commit `CommittedFail`.
  - **`Cancel(tid, r)` inside `Db.tx`**: Synchronous SQL `ROLLBACK` (zero row written). Because `Db.tx : !CPS`, no suspension exists; `Abort(Cont)` cleanly unwinds non-DB inner `ScopeLease`s (e.g., `Observe.span`) in LIFO order.
  - **`Halt(h)`**:
    - *Before* Postgres `COMMIT`: SQL rolls back; no row exists.
    - *After* Postgres `COMMIT` (commit-ack lost): `CommittedOk` is durably stored, so retry recovers the exact `Ok(v)` (resolving Postgres commit-ack ambiguity).
    - *Downstream `Halt`* (e.g., `OpaqueNonIdempotentE2` `AMBIGUOUS_HALT`): Law R8 freezes remaining `compensate` frames and transitions the workflow to `Halted` for operator reconciliation.

* **Lock `IDEMP-2` (Ban `compensate` Inside `Db.tx` + Atomic Saga Compensation Tombstone):**
  - **Static Compile-Time Ban (`E-REC-COMPENSATE-IN-TX`)**: Attaching `compensate { ... }` to any `let` statement lexically inside `with Db.tx { ... }` is a hard compile error. Inside `Db.tx`, ACID `ROLLBACK` is the sole undo mechanism; `compensate` wraps the *outer* committed `Db.tx` step.
  - **Compensation Tombstone (Defeating Attack 4A)**: When a `let x = with Db.tx(idempotency: k) { ... } compensate { ... }` unwinds on a downstream `Fail`/`Cancel`, the runtime automatically:
    1. Derives the compensation idempotency key `k_comp = BLAKE3("GIFT:IDEMP:COMP:V1\0" || k)` for the compensation transaction, AND
    2. Atomically transitions the original `(tenant_id, k)` row in `gift_idempotency` from **`CommittedOk -> Compensated`** inside the compensation transaction!
  - Any subsequent client retry with the original `k` sees `status == Compensated` and returns **`Fail(DbErr.IdempotencyCompensated(k))`** (`HTTP 409/410`), forcing the caller to issue a fresh idempotency key for a new attempt and **permanently closing the Free-Money Exploit**.

* **Lock `IDEMP-3` (Affine `Cont` × `Db.tx` Deterministic LIFO Unwind):**
  - Under Wadler's core $\lambda_{\text{Gift}}$, `! E` is 0-shot `Fail<E>` and `Cont` is affine-with-mandatory-cancel-finalizer. When `fail e` fires inside `Db.tx`, `Abort(Cont)` executes synchronously in strict LIFO order:
    1. Close inner non-DB `ScopeLease`s (`Observe.span`, scratch buffers).
    2. Execute `Db.tx` SQL `ROLLBACK`.
    3. Propagate `Fail(e)` to the enclosing `catch` or outer `compensate` stack (which unmasks expired forward timeouts and runs under `[limits.saga]` budget per Law R7).

---

## 5. Extended `FOLLOW_TYPE_ARGS` × Call-Site `var` × `while true` × Contextual Keywords

### Attack Scenarios

**Attack 5A — Real Parser Collision in M32's Extended `FOLLOW_TYPE_ARGS`:**
M32 Track 10 extended `FOLLOW_TYPE_ARGS` with binary operators (`+`, `-`, `*`, `==`, `&&`, ...) to support `size_of<Header> + 16`. Now feed the parser:
```gift
bar(a < Mode.Fast, Mode.Slow > -1)
```
Trace the speculative `<T>` parser at `<`:
1. `Mode.Fast` is a valid `TypeRef` (`Path` of `UpperIdent`s).
2. `,` separates `TypeArg`s.
3. `Mode.Slow` is a valid `TypeRef`.
4. `>` closes `TypeArgs`.
5. Next token is `-` — which M32 Track 10 put in `FOLLOW_TYPE_ARGS`!
Result: `bar(a < Mode.Fast, Mode.Slow > -1)` **misparses** as `bar((a<Mode.Fast, Mode.Slow>) - 1)` instead of two boolean comparisons `bar((a < Mode.Fast), (Mode.Slow > -1))`!

**Attack 5B — Call-Site `var` Placed at Unary Operator Precedence:**
`13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md` §4 listed `var (call-site mutable arg)` at Precedence Tier 2 alongside unary `-` and `!`. If `var` were a general unary expression operator, `let y = var x + 1` or `push(var (a + b), 1)` would parse as valid expressions and collide semantically with `VarStmt`.

**Attack 5C — Contextual Keywords (`const`, `states`, `from`, `decide`) & `while true`:**
Potential ambiguities: `let const = 1` vs `const let x = 1`, `let states = 1` vs `states { ... }` vs `if states { ... }`, `fn decide(x)` vs `decide "..."`, `on transfer(from: Account)` vs `on ship() from Paid -> Shipped`, and `while true` vs `while CONST_FLAG`.

### Root Cause
1. Allowing `EXTENDED_BINOP_FOLLOW` (`+`, `-`, `*`, `==`, `&&`, ...) after **multi-argument** `<T, U>` created a comma-list collision with `(a < EnumA, EnumB > -1)`.
2. Call-site `var` was documented in the expression precedence table instead of strictly in the `Arg` grammar production.

### Surgical Resolution Lock

* **Lock `G-LT-1` (Split `FOLLOW_TYPE_ARGS` Proof — 100% Unambiguous $O(N)$):**
  Partition `FOLLOW_TYPE_ARGS` into two disjoint sets based on whether the speculative `<...>` contains a comma (arity `>= 2`) or is single-arg (arity `== 1`):
  - `STRICT_FOLLOW = { '(', '{', '.', '[', '?', 'as', 'is', '|>', ',', ')', ']', ';', '}', EOF }` — valid after **any** arity (`<T>` or `<K, V>`).
  - `BINOP_FOLLOW = { '+', '-', '*', '/', '%', '+?', '-?', '*?', '/?', '%?', '==', '!=', '&&', '||', '??', '==>' }` — valid **ONLY when arity `== 1` (zero `,` inside `<...>`) AND NOT followed by a sign-attached numeric literal without space? Even better: arity `== 1` alone ALREADY kills `bar(a < Mode.Fast, Mode.Slow > -1)`!**
  - **Exhaustive Proof Table (All Adversarial Cases):**
    | Input | Speculative `<...>` Trace | Token After `>` / Failure Point | Deterministic Parse | Complexity |
    | :--- | :--- | :--- | :--- | :---: |
    | `a < b && c > d` | `b` is `LowerIdent` (invalid `TypeRef` start) | Fails immediately at `b` | `(a < b) && (c > d)` | $O(1)$ |
    | `a < Mode.Fast && b > Mode.Slow` | `Mode.Fast` valid, next is `&&` (not `,` or `>`) | Fails immediately at `&&` | `(a < Mode.Fast) && (b > Mode.Slow)` | $O(1)$ |
    | `bar(a < Mode.Fast, Mode.Slow > c)` | 2 args; `c` is `LowerIdent` (in neither set) | Fails at `c` | `bar(a < Mode.Fast, Mode.Slow > c)` | $O(1)$ |
    | `bar(a < Mode.Fast, Mode.Slow > -1)` | 2 args (has `,`); `-` ∉ `STRICT_FOLLOW` | Fails at `-` | `bar(a < Mode.Fast, Mode.Slow > -1)` | $O(1)$ |
    | `f<T>(x) + 1` | 1 arg; `(` ∈ `STRICT_FOLLOW` | Succeeds at `(` | `(f<T>(x)) + 1` | $O(1)$ |
    | `Map<Str<32>, Int>.new()` | 2 args; `.` ∈ `STRICT_FOLLOW` | Succeeds at `.` | `(Map<Str<32>, Int>).new()` | $O(1)$ |
    | `size_of<Header> + 16` | 1 arg; `+` ∈ `BINOP_FOLLOW` | Succeeds at `+` | `(size_of<Header>) + 16` | $O(1)$ |
  - Combined with the 1-bit `failed_lt` bitset, worst-case parse time across arbitrarily nested `<` tokens remains **strictly $O(N)$**.

* **Lock `G-VAR-2` (Call-Site `var` Restricted Strictly to `Arg` Production):**
  - Remove `var` from general unary expression precedence. Lock exact EBNF:
    ```ebnf
    Arg       ::= ( LowerIdent ":" )? ( "var" PlaceExpr | Expr )
    PlaceExpr ::= LowerIdent ( "." LowerIdent | "[" Expr "]" )*
    ```
  - `push(var buf, item)`, `swap(var xs[i], var xs[j])`, and `transfer(from = var src, to = var dst)` parse cleanly in LL(1). `f(var (a + b))` and `let y = var x + 1` fail with **`E-SYN-VAR-ARG-NOT-PLACE`**. Zero collision with `VarStmt` (`"var" LowerIdent ... "="`), which appears only in `Stmt` position.

* **Lock `G-WHILE-3` (`while true` Divergence Rule):**
  - Only the literal token sequence `while true { ... }` (AST `Expr::BoolLit(true)`) triggers CFG false-edge pruning, giving the loop type `join(break_exprs)` (or `Never` if zero `break`s). Any other condition (`while flag`, including `const let FLAG = true`) always has type `Unit` and rejects valued `break expr` (`E-TYP-BREAK-VAL-IN-COND-WHILE`).

* **Lock `G-CTX-4` (Bounded LL(2) Non-Ambiguity Proof for All 4 Contextual Keywords):**
  | Contextual Word | Recognized As Keyword ONLY When | Counter-Example & Disjointness Proof |
  | :--- | :--- | :--- |
  | `const` | (1) `LA(1)=="const"` ∧ `LA(2) ∈ {fn, let, if, for}` (same line, no virtual `;`); (2) Inside `TypeParams`: `LA(1)=="const"` (regular type params are `UpperIdent`, so `LowerIdent ∩ UpperIdent = ∅`) | `let const = 1` starts with global `let`; `const + 1` has `LA(2)=="+"`; `const(x)` has `LA(2)=="("`. **100% LL(2) disjoint.** |
  | `states` | ONLY inside `DesignMember` when `LA(1)=="states"` ∧ `LA(2)=="{"` | Bare field `states: Vec<Text>` has `LA(2)==":"`; inside `Block`/`Expr` (`let states = 1`, `if states { ... }`), `states` is never a keyword. **100% LL(2) disjoint.** |
  | `from` | ONLY inside `OnDecl` header *after* `ParamList` + optional `ReturnClause`, when `LA(1)=="from"` ∧ `LA(2)==UpperIdent` | Param `on transfer(from: Account)` is inside `ParamList` with `LA(2)==":"`; inside `Block`/`Expr`, `from` is ordinary `LowerIdent`. **100% LL(2) disjoint.** |
  | `decide` | ONLY when `LA(1)=="decide"` ∧ `LA(2)==StrLit` (same line, no virtual `;`) in `TopItem` or `Expr` | `fn decide(x)` / `let decide = 1` are preceded by global `fn`/`let`; normal `LowerIdent` can never be directly followed by `StrLit` without `(` or an operator. **100% LL(2) disjoint.** |

---

## 6. Hoare Evidence Lattice (`Proven > Dst > Trust`) × Typestate Reachability (`P2.5`) × `by trust` Expiry

### Attack Scenarios

**Attack 6A — Intra-Design `by trust` Poisoning a `conserves ... by smt` Proof:**
```gift
fn external_fee(amt: Money<Usd>) -> Money<Usd> { ... }
spec FeeContract for external_fee {
  must result <= amt by trust(owner: "@payments", expires: "2027-02-01", ticket: "PAY-109")
}

design Escrow(id: Str<32>) {
  amount: Money<Usd> #1
  var released: Money<Usd> #2
  on release() -> Unit ! EscrowErr from Funded -> Released {
    let fee = external_fee(amount)
    released = amount -? fee      // Relies on `fee <= amount` (`by trust`)!
    state = .Released
  }
  spec Laws {
    conserves amount by smt       // Claims `Proven`, but secretly rests on `by trust`!
  }
}
```

**Attack 6B — Vacuous Guard Hiding Dead State from `P2.5` + Emergency Hotfix Scope Creep:**
1. An `on` transition `from Paid -> Refunded` has `when false else fail .Closed` (or a contradictory guard). `P2.5`'s syntactic $O(V+E)$ graph walk sees the edge `Paid -> Refunded` and reports `Refunded` reachable, even though it is semantically dead.
2. Under `gift build --emergency-hotfix --incident INC-999`, an expired `by trust` override could inadvertently weaken or skip unrelated `GFC1 v2` `Proven` checks if not strictly isolated.

### Root Cause
1. Evidence Lattice transitivity (`Proven > Dst > Trust`) must apply **recursively to every assumption** entering a `P6` VC (intra-design helpers, `on` guards, and cross-design imports), not just inter-design `G_design` boundaries.
2. Syntactic graph reachability (`P2.5`) and semantic guard satisfiability (`P6`) lacked a formal stratification contract.

### Surgical Resolution Lock

* **Lock `EV-1` (Universal Evidence Lattice Closure — Zero Proof Laundering):**
  - Every `P6` verification condition `φ` records its full transitive assumption dependency set `Assump(φ)` where each assumption carries `lvl(a) ∈ { Proven, Dst, Trust }`.
  - The certified strength of `φ` is `eff_lvl(φ) = min({ declared_lvl(φ) } ∪ { lvl(a) | a ∈ Assump(φ) })`.
  - **Hard Compile Error (`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`):** Any `conserves`, `must`, or `forbid` clause declared `by smt` / `by induction` / `by rank` **MUST have `eff_lvl(φ) == Proven`**. Importing a `by dst` or `by trust` postcondition from a helper `fn`, `on` guard, or sibling `design` is rejected.
  - **Two Valid Resolutions for Attack 6A:**
    1. *Runtime Guard Upgrade (Recommended):* Add `when fee <= amount else fail .InvalidFee` inside `on release`. Now `P6` proves `conserves amount by smt` unconditionally from the runtime check alone (`Assump = ∅`, `eff_lvl = Proven`).
    2. *Explicit Downgrade:* Mark the clause `by trust(...)` (or `VerifiedModulo([trust_id])` in `GFC1 v2` header metadata — never granted a clean `Proven` badge).

* **Lock `EV-2` (Two-Tier Reachability: `P2.5` Structural + `P6` Semantic Satisfiability):**
  - **`P2.5` (Structural, $O(V+E)$, Always-On):** Proves graph reachability (`E-STATE-UNREACHABLE`) and deadlock-freedom (`E-STATE-DEAD-END`) purely from `states { ... }` and `on ... from S1 -> S2` headers. Completely decoupled from `by trust` expiry.
  - **`P6` (Semantic Guard SAT):** For every `on` transition `from S1 -> S2`, `P6` checks `SAT(state_inv(S1) ∧ guard)`. An `UNSAT` guard emits **`W-STATE-VACUOUS-TRANSITION`** (hard error under `--strict`), catching dead transitions invisible to `P2.5`.

* **Lock `EV-3` (`--emergency-hotfix` Strict Isolation):**
  - `gift build --emergency-hotfix --incident INC-...` **ONLY** waives the expiry timestamp check on existing `by trust` clauses (emitting a signed `TrustExpiredOverride` entry to `GFAUDIT1`).
  - Because `Lock EV-1` mathematically guarantees **zero `by smt` / `conserves` proofs can ever depend on `by trust`**, an emergency hotfix **cannot** weaken, bypass, or taint any `GFC1 v2` `Proven` certificate or Wall 2 verification (**+0 LOC Wall 2 TCB**).

---

## 7. `Money<C: Currency>` × `Decimal<S>` × FX Conversion

### Attack Scenarios

**Attack 7A — Currency-Mixing Escape Hatch:**
`Money<Usd>` and `Money<Eur>` both wrap `Decimal<2>`. If `Money<C>` provides implicit coercion to `Decimal<C.SCALE>` or arithmetic over raw decimals, `usd + eur` compiles silently. Worse, mixing `Money<Jpy>` (`Decimal<0>`) and `Money<Kwd>` (`Decimal<3>`) via untyped minor-unit integers corrupts values by $1000\times$.

**Attack 7B — Multi-Currency `conserves` Breakdown & FX Arbitrage:**
Converting `100.01 USD` to `EUR` at rate `0.9137` yields `91.379137 EUR` -> rounded to `91.38 EUR` with `-0.000863 EUR` rounding dust.
1. `Money<Usd> + Money<Eur>` is rightly a type error, so naive `conserves usd + eur` cannot typecheck.
2. An unvalidated `FxQuote<Usd, Eur>` with `rate <= 0` or an expired timestamp could allow unbounded money creation.

### Root Cause
Single-currency phantom types prevent direct mixing, but cross-currency conversion requires both a **sealed quote-validation airlock** and a **double-entry per-currency conservation law** that accounts for exact sub-cent rounding residuals within `QF_LIA` + `0x08 EuclidScale`.

### Surgical Resolution Lock

* **Lock `FX-1` (Sealed `opaque type Money<C: Currency>`):**
  - Defined in `std.money`:
    ```gift
    export effect Currency { const ISO_CODE: Str<3>; const SCALE: U8 }
    export opaque type Money<C: Currency> = Decimal<C.SCALE>
    ```
  - Operators `+`, `-`, `+?`, `-?`, `<`, `<=`, `==`, `!=` are strictly homogeneous (`Money<C> × Money<C>`). `Money<Usd> + Money<Eur>` fails statically with **`E-TYP-CURRENCY-MISMATCH`**.
  - Zero implicit coercion to `Decimal<S>`. Read-only `.minor_units() -> I128` is strictly for wire/UI display; `.from_minor(n: I128) -> Money<C>` is explicit and currency-tagged.

* **Lock `FX-2` (Verified `FxQuote<Src, Dst>` & Exact `EuclidScale` Residual Law):**
  - `opaque type FxQuote<Src: Currency, Dst: Currency>` is constructible ONLY via:
    `FxQuote.verify(raw: Untrusted<RawFxQuote>, now: WallTime) -> FxQuote<Src, Dst> ! FxErr`
    which enforces `rate > 0` (`Decimal<8>`), `now <= expires_at`, `Src != Dst`, and records `quote_id: QuoteId`.
  - Conversion returns a self-balancing **`FxLeg<Src, Dst>`**:
    ```gift
    export type FxLeg<Src: Currency, Dst: Currency> = {
      sold: Money<Src>,
      bought: Money<Dst>,
      rounding_residual: Decimal<8>,   // Exact signed dust in Dst currency
      quote_id: QuoteId,
    }
    ```
  - `std.money.convert` ships with a pre-verified `spec` postcondition discharged via existing `GFC1 v2` opcode **`0x08 EuclidScale`** (**+0 LOC Wall 2 TCB**):
    `sold.as_dec8() * quote.rate == bought.as_dec8() + rounding_residual` with `|rounding_residual| <= half_ulp(Dst.SCALE)`.

* **Lock `FX-3` (Per-Currency Double-Entry `conserves` Law):**
  - Multi-currency designs NEVER sum across distinct currencies. Instead, FX conversions execute as atomic double-entry transfers against an explicit `fx_treasury` (house nostro) book, so each currency satisfies an exact, linear `by smt` conservation law:
    ```gift
    spec MultiCurrencyLedger {
      conserves sum(accounts, a => a.usd) + fx_treasury.usd by smt
      conserves sum(accounts, a => a.eur) + fx_treasury.eur by smt
      must fx_treasury.rounding_dust_eur == old(fx_treasury.rounding_dust_eur) +? leg.rounding_residual by smt
    }
    ```
    - User USD `-100.01`, Treasury USD `+100.01` -> **USD conserved (`Δ = 0`)**.
    - User EUR `+91.38`, Treasury EUR `-91.38` -> **EUR conserved (`Δ = 0`)**.
    - Sub-cent rounding dust (`-0.000863 EUR`) is explicitly booked to `fx_treasury.rounding_dust_eur`, keeping 100% of VCs in decidable linear/Euclidean arithmetic.

---

## 8. Zero-Column-Alignment `gift fmt` × `states { ... }` × `|>` Multi-Line Query Pipelines

### Attack Scenario
M32 Track 8 locked the **Zero Column Alignment Law** ($O(1)$ diff locality) and canonical formatter rules `F1`–`F10`, but M32's newly added `states { ... }`, `on ... from S1 | S2 -> S3`, `|>` `RelPlan` pipelines, and `const` / call-site `var` constructs lacked pinned formatting rules. Without exact canonicalization, humans and AI agents produce divergent layouts and noisy PR diffs.

### Root Cause
Formatter specification `F1`–`F10` predated the finalization of Tracks 3, 4, 5, and 10's syntax extensions.

### Surgical Resolution Lock (Extending `F1`–`F10` to 100% of Gift v1.0)

* **Lock `F9.b` (Canonical `states { ... }` Formatting — Zero Column Alignment):**
  1. **Zero padding:** Exactly 1 space before `->`, `{`, and `|` — NEVER vertically align `->` or `{` across sibling state lines.
  2. **Terminal states omit empty `{}`:** Parser accepts optional `{}`, and `gift fmt` normalizes empty-payload terminal states to bare `UpperIdent` (e.g., `Released`, `Refunded`, not `Released {}`).
  3. **Payload line-breaking:**
     - `<= 80` chars AND `<= 2` fields: single line (`Paid { paid_at: WallTime, tx_id: TxId } -> Shipped | Refunded`).
     - `> 80` chars OR `>= 3` fields: explode fields `+2` spaces (1 field per line, no trailing comma on newline-terminated members), closing `}` on the same line as `-> Target1 | Target2`.
  4. **Edge wrapping (`> 100` chars):** Break **before** `|` on `+4` indent:
     ```gift
     states {
       Draft -> Paid | Cancelled
       Paid { paid_at: WallTime, tx_id: TxId } -> Shipped | Refunded
       Shipped {
         carrier: Carrier
         tracking_id: TrackingId
         shipped_at: WallTime
       } -> Delivered
           | Returned
       Delivered
       Refunded
       Cancelled
     }
     ```

* **Lock `F2.b` (Canonical `on ... from ... -> ...` 3-Stage Signature Ladder):**
  - Canonical clause order: `ReturnClause` -> `FromClause` -> `WithClause` (matching `APPENDIX_A_FROZEN_EBNF.ebnf`).
  - **Stage 1 (`<= 100` chars):** Single line.
  - **Stage 2 (`> 100` chars):** Explode params 1-per-line if `> 2` params or `> 100` chars; break `-> Ret ! Err`, `from S1 | S2 -> S3`, and `with Eff1 + Eff2` onto `+2` indented lines; opening `{` stays at the end of the final clause:
    ```gift
    on refund(
      reason: Str<128>,
      key: Str<64>,
    )
      -> RefundId ! OrderErr
      from Paid | Shipped -> Refunded
      with Db + Payments {
      ...
    }
    ```

* **Lock `F10.b` (Canonical `|>` Multi-Line Query Pipelines):**
  - **Single stage (`1` `|>` AND `<= 80` chars):** Single line (`items |> sum()`).
  - **Multi-stage (`>= 2` `|>` OR `> 80` chars):** **Leading `|>`** on `+2` indented lines, 1 stage per line (never trailing `|>`), guaranteeing $O(1)$ single-line diff when adding, removing, or reordering query clauses:
    ```gift
    let summary = Order.query()
      |> filter(o => o.created_at >= cutoff)
      |> group_by(o => o.currency)
      |> agg(g => {
        count: g.count(),
        total: g.sum(o => o.amount),
      })
      |> all()?
    ```
  - Record literals inside `agg` follow Zero Column Alignment (single space after `:`, trailing comma on multi-line entries).

* **Lock `F10.c` (`const` & Call-Site `var` Formatting):**
  - Single space after `const` (`const fn`, `const let`, `const if`, `const for`).
  - Single space after call-site `var` (`push(var buf, item)`); named mutable args use single spaces around `=` (`transfer(from = var src, to = var dst)`), zero vertical alignment.

---

## 9. Consolidated New Diagnostics & `gift.toml` Delta Registry

### New Static Diagnostics Locked in Round-2 Audit

| Code | Severity | Trigger |
| :--- | :---: | :--- |
| `E-STATE-STALE-ACROSS-YIELD` | Error | Calling a mutating `on` transition on a `StaleView<D<S>>` carried across a CPS suspension point (`TS-CPS-2`) |
| `E-WIRE-STATE-EVOLUTION-BREAK` | Error | Removing/narrowing a `states` node held by live `PersistedCps<S>` frames without an Axiom A2 `SchemaLens` (`TS-CPS-3`) |
| `E-IFC-SECRET-SIZE-LEAK` | Error | Calling `size_of` / `layout_of` on `Secret<T>` or any `contains_secret` type outside `std.crypto` (`REF-SECRET-2`) |
| `E-REC-COMPENSATE-IN-TX` | Error | Registering a `compensate { ... }` frame lexically inside `with Db.tx(...)` (`IDEMP-2`) |
| `E-SYN-VAR-ARG-NOT-PLACE` | Error | Using call-site `var` on a non-place expression (e.g., `f(var (a + b))`) (`G-VAR-2`) |
| `E-TYP-BREAK-VAL-IN-COND-WHILE` | Error | Using `break expr` (non-`Unit`) inside a conditional `while cond` rather than `while true` (`G-WHILE-3`) |
| `W-STATE-VACUOUS-TRANSITION` | Warn / Strict Err | `P6` detects `UNSAT(state_inv(S1) ∧ guard)` on an `on` transition (`EV-2`) |

### New `gift.toml` Limit Sections (Completing `APPENDIX_B_GIFT_TOML_LIMITS.toml`)
```toml
[limits.saga]
compensate_timeout_ms = 30_000        # Unmasked budget for LIFO compensate unwind (Law R7)
max_compensate_retries = 8

[limits.const_eval]
max_fuel_steps = 1_000_000            # P3.75 gift-vm Role 4 air-gapped fuel cap
max_slab_bytes = 4_194_304            # SafeBumpSlab ceiling per const eval unit

[limits.idempotency]
default_ttl_secs = 86_400             # gift_idempotency retention window
```

---

## 10. Master Spec Bundle Hygiene Errata (M30 -> M32 -> M33 Sync)

During inspection of `gift_vnext_master_spec_m1_m32/`, three minor residual drifts were identified and are hereby queued for the M33 SSOT consolidation:
1. **`APPENDIX_A_FROZEN_EBNF.ebnf` (lines 63–64):** Still lists `StateDecl ::= "state" ...` in the M30 body above the M32 delta comments (line 108 bans `state { ... }` via `E-SYN-DESIGN-NO-STATE-BLOCK`). Remove `StateDecl` from `DesignMember` and fold `StatesDecl`, updated `OnDecl`, `Arg`, and split `FOLLOW_TYPE_ARGS` into the main grammar body.
2. **`13_ONE_PAGE_LANGUAGE_REFERENCE_CARD.md` (line 39 & lines 67–68):**
   - Remove `var (call-site mutable arg)` from Precedence Tier 2 (it is an `Arg` prefix per Lock `G-VAR-2`, not a general unary expression operator).
   - Normalize `Released {}` / `Refunded {}` in the §6 Mini-Capstone to `Released` / `Refunded` per Lock `F9.b`.
3. **`APPENDIX_B_GIFT_TOML_LIMITS.toml`:** Append `[limits.saga]`, `[limits.const_eval]`, and `[limits.idempotency]` from §9 above.

---

*Coherence Verdict: **PASS (8/8 Cross-Feature Collision Zones Closed)**. Zero global keywords added (30 frozen), zero `@` attributes, +0 LOC Wall 2 TCB, 100% deterministic LL(2)/$O(N)$ grammar.*
